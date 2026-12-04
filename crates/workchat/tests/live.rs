//! A check against a real chat server (Milestone 18). Not run normally:
//! start a test server with accounts `ada` and `ben` (password
//! `test-password`), then:
//!
//! `WORKCHAT_SERVER=http://127.0.0.1:8008 cargo test -p meridian-workchat
//! --test live -- --ignored --nocapture`

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::time::Duration;

use meridian_homenet::{ContactState, Conversation};
use meridian_workchat::WorkChat;

const PASSWORD: &str = "test-password";

async fn settle(chats: &[&WorkChat]) {
    for _ in 0..3 {
        for c in chats {
            c.sync(500).await.expect("sync");
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

#[tokio::test]
#[ignore]
async fn two_people_at_work() {
    let server = std::env::var("WORKCHAT_SERVER").expect("WORKCHAT_SERVER");
    let tmp = std::env::temp_dir().join(format!("workchat-live-{}", std::process::id()));
    let ada = WorkChat::sign_in(&tmp.join("ada"), &server, "ada", PASSWORD)
        .await
        .expect("ada signs in");
    let ben = WorkChat::sign_in(&tmp.join("ben"), &server, "ben", PASSWORD)
        .await
        .expect("ben signs in");
    settle(&[&ada, &ben]).await;
    let (a, b) = (ada.me(), ben.me());
    eprintln!("signed in: {a} and {b}");

    // The directory finds Ben.
    let found = ada.search("ben").await.expect("search");
    eprintln!("Ada searched for ben: {found:?}");
    assert!(
        found.iter().any(|(id, _)| *id == b),
        "the directory finds Ben"
    );

    // Ada asks to add Ben: he sees a request, she sees "waiting".
    ada.act("request", &args(&[&b])).await.expect("request");
    settle(&[&ada, &ben]).await;
    let book = ben.book().await.unwrap();
    let c = book.contact(&a).expect("Ben sees Ada's request");
    assert_eq!(c.state, ContactState::Incoming);
    assert_eq!(
        ada.book().await.unwrap().contact(&b).unwrap().state,
        ContactState::Requested
    );

    // Ben adds her; both are contacts; messages go both ways (encrypted).
    ben.act("answer", &args(&[&a, "add"]))
        .await
        .expect("answer");
    settle(&[&ada, &ben]).await;
    assert_eq!(
        ada.book().await.unwrap().contact(&b).unwrap().state,
        ContactState::Accepted
    );
    ada.act("send", &args(&["direct", &b, "Hi Ben"]))
        .await
        .expect("ada sends");
    settle(&[&ada, &ben]).await;
    ben.act("send", &args(&["direct", &a, "Hi Ada"]))
        .await
        .expect("ben sends");
    settle(&[&ada, &ben]).await;
    let texts = |book: meridian_homenet::Book, other: &str| -> Vec<String> {
        book.conversation(&Conversation::Direct(other.to_string()))
            .into_iter()
            .map(|m| m.text.clone())
            .collect()
    };
    let ben_sees = texts(ben.book().await.unwrap(), &a);
    let ada_sees = texts(ada.book().await.unwrap(), &b);
    eprintln!("Ben sees {ben_sees:?}; Ada sees {ada_sees:?}");
    assert_eq!(ben_sees, ["Hi Ben", "Hi Ada"]);
    assert_eq!(ada_sees, ["Hi Ben", "Hi Ada"]);

    // A room: Ben is only invited until he accepts.
    ada.act("create-room", &args(&["Planning", &b]))
        .await
        .expect("create room");
    settle(&[&ada, &ben]).await;
    let book = ben.book().await.unwrap();
    let inv = book.invitations.first().expect("Ben is invited").clone();
    assert_eq!(inv.name, "Planning");
    assert!(book.rooms.is_empty(), "not in the room before accepting");
    ben.act("accept", &args(&[&inv.room]))
        .await
        .expect("accept");
    settle(&[&ada, &ben]).await;
    ada.act("send", &args(&["room", &inv.room, "Agenda?"]))
        .await
        .expect("room send");
    settle(&[&ada, &ben]).await;
    let book = ben.book().await.unwrap();
    let room_texts: Vec<_> = book
        .conversation(&Conversation::Room(inv.room.clone()))
        .into_iter()
        .map(|m| m.text.clone())
        .collect();
    assert_eq!(room_texts, ["Agenda?"]);

    // Ben blocks Ada: her messages no longer reach him.
    ben.act("block", &args(&[&a])).await.expect("block");
    settle(&[&ada, &ben]).await;
    let _ = ada
        .act("send", &args(&["direct", &b, "Still there?"]))
        .await;
    settle(&[&ada, &ben]).await;
    let book = ben.book().await.unwrap();
    assert_eq!(book.contact(&a).unwrap().state, ContactState::Blocked);
    assert!(
        !texts(book, &a).iter().any(|t| t == "Still there?"),
        "blocked: nothing from Ada arrives"
    );
    eprintln!("ALL GOOD");
    let _ = std::fs::remove_dir_all(&tmp);
}

/// The key backup (your request): a new computer reads earlier messages
/// once the recovery key is entered. Needs a fresh account named in
/// WORKCHAT_FRESH (password `test-password`).
#[tokio::test]
#[ignore]
async fn new_computer_reads_old_messages_with_the_recovery_key() {
    use meridian_workchat::KeyBackup;
    let server = std::env::var("WORKCHAT_SERVER").expect("WORKCHAT_SERVER");
    let user = std::env::var("WORKCHAT_FRESH").expect("WORKCHAT_FRESH");
    let tmp = std::env::temp_dir().join(format!("workchat-keys-{}", std::process::id()));

    // First computer: the backup is set up and the recovery key shown once.
    let first = WorkChat::sign_in(&tmp.join("first"), &server, &user, PASSWORD)
        .await
        .expect("sign in");
    let key = match first.key_backup().await.expect("key backup") {
        KeyBackup::NewKey(k) => k,
        other => panic!("expected a new recovery key, got {other:?}"),
    };
    eprintln!("recovery key has {} characters", key.len());
    first
        .act("create-room", &args(&["Notes"]))
        .await
        .expect("room");
    settle(&[&first]).await;
    let room = first
        .book()
        .await
        .unwrap()
        .rooms
        .first()
        .expect("the room")
        .id
        .clone();
    first
        .act("send", &args(&["room", &room, "An old secret"]))
        .await
        .expect("send");
    settle(&[&first]).await;
    // Give the backup time to upload the message's key.
    tokio::time::sleep(Duration::from_secs(5)).await;
    settle(&[&first]).await;

    // A new computer: it needs the key, and can't read the old message yet.
    let second = WorkChat::sign_in(&tmp.join("second"), &server, &user, PASSWORD)
        .await
        .expect("sign in 2");
    assert_eq!(
        second.key_backup().await.expect("state"),
        KeyBackup::NeedKey
    );
    assert!(second.needs_key());
    let texts = |b: meridian_homenet::Book| -> Vec<String> {
        b.conversation(&Conversation::Room(room.clone()))
            .into_iter()
            .map(|m| m.text.clone())
            .collect()
    };
    eprintln!("before the key: {:?}", texts(second.book().await.unwrap()));
    assert!(
        second.recover("not the key").await.is_err(),
        "a wrong key is refused"
    );

    // With the key: the old message can be read.
    second.recover(&key).await.expect("recover");
    let mut seen = Vec::new();
    for _ in 0..10 {
        settle(&[&second]).await;
        seen = texts(second.book().await.unwrap());
        if !seen.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    eprintln!("after the key: {seen:?}");
    assert_eq!(seen, ["An old secret"]);
    assert!(!second.needs_key());
    eprintln!("KEYS GOOD");
    let _ = std::fs::remove_dir_all(&tmp);
}
