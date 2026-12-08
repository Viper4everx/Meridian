//! Checks against a real chat server (Milestones 18 and 19). Not run normally:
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

    // Milestone 19: everyone in the organization is in everyone's
    // contacts; Ada starts a chat with Ben, his computer joins it.
    assert!(ada.ensure_org(&a).await.expect("org room"));
    assert!(ben.ensure_org(&a).await.expect("org room"));
    settle(&[&ada, &ben]).await;
    assert!(ben.book().await.unwrap().network.iter().any(|(id, _)| *id == a));
    ada.act("start-chat", &args(&[&b])).await.expect("start chat");
    settle(&[&ada, &ben]).await;
    settle(&[&ada, &ben]).await;
    assert_eq!(
        ben.book().await.unwrap().contact(&a).unwrap().state,
        ContactState::Accepted
    );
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

/// A lost recovery key: a new one is made on the new computer (with the
/// password). Messages from after that can be read on a third computer with
/// the new key; the old key no longer works.
#[tokio::test]
#[ignore = "needs a test server: WORKCHAT_SERVER and a fresh account WORKCHAT_LOST"]
async fn a_lost_recovery_key_is_replaced() {
    use meridian_workchat::KeyBackup;
    let server = std::env::var("WORKCHAT_SERVER").expect("WORKCHAT_SERVER");
    let user = std::env::var("WORKCHAT_LOST").expect("WORKCHAT_LOST");
    let tmp = std::env::temp_dir().join(format!("workchat-lost-{}", std::process::id()));

    let first = WorkChat::sign_in(&tmp.join("first"), &server, &user, PASSWORD)
        .await
        .expect("sign in");
    let old_key = match first.key_backup().await.expect("key backup") {
        KeyBackup::NewKey(k) => k,
        other => panic!("expected a new recovery key, got {other:?}"),
    };
    first
        .act("create-room", &args(&["Notes"]))
        .await
        .expect("room");
    settle(&[&first]).await;
    let room = first.book().await.unwrap().rooms.first().expect("the room").id.clone();
    first
        .act("send", &args(&["room", &room, "Before the new key"]))
        .await
        .expect("send");
    settle(&[&first]).await;
    tokio::time::sleep(Duration::from_secs(5)).await;

    // A new computer, and the key is lost: make a new one.
    let second = WorkChat::sign_in(&tmp.join("second"), &server, &user, PASSWORD)
        .await
        .expect("sign in 2");
    assert_eq!(second.key_backup().await.expect("state"), KeyBackup::NeedKey);
    assert!(
        second.new_key("wrong password").await.is_err(),
        "a wrong password is refused"
    );
    // The mistake lost nothing: the old key still unlocks.
    assert_eq!(second.key_backup().await.expect("state"), KeyBackup::NeedKey);
    let spare = WorkChat::sign_in(&tmp.join("spare"), &server, &user, PASSWORD)
        .await
        .expect("sign in spare");
    let _ = spare.key_backup().await;
    spare.recover(&old_key).await.expect("the old key still works");
    let new_key = second.new_key(PASSWORD).await.expect("new key");
    assert_ne!(new_key, old_key);
    assert!(!second.needs_key());
    settle(&[&second]).await;
    second
        .act("send", &args(&["room", &room, "After the new key"]))
        .await
        .expect("send 2");
    settle(&[&second]).await;
    tokio::time::sleep(Duration::from_secs(5)).await;

    // A third computer: the old key doesn't work, the new one does.
    let third = WorkChat::sign_in(&tmp.join("third"), &server, &user, PASSWORD)
        .await
        .expect("sign in 3");
    assert_eq!(third.key_backup().await.expect("state"), KeyBackup::NeedKey);
    assert!(third.recover(&old_key).await.is_err(), "the old key is refused");
    third.recover(&new_key).await.expect("recover with the new key");
    let mut seen = Vec::new();
    for _ in 0..10 {
        settle(&[&third]).await;
        seen = third
            .book()
            .await
            .unwrap()
            .conversation(&Conversation::Room(room.clone()))
            .into_iter()
            .map(|m| m.text.clone())
            .collect();
        if !seen.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    eprintln!("third computer sees: {seen:?}");
    assert_eq!(seen, ["After the new key"]);
    eprintln!("NEW KEY GOOD");
    let _ = std::fs::remove_dir_all(&tmp);
}

/// Roles (Milestone 19). Needs a chat server with no organization room yet
/// and four fresh accounts named in WORKCHAT_ORG, e.g. `it,ana,bo,cy`:
/// the first is the first Admin.
#[tokio::test]
#[ignore]
async fn roles_in_an_organization() {
    use meridian_workchat::Role;
    let server = std::env::var("WORKCHAT_SERVER").expect("WORKCHAT_SERVER");
    let names = std::env::var("WORKCHAT_ORG").expect("WORKCHAT_ORG");
    let names: Vec<&str> = names.split(',').collect();
    let tmp = std::env::temp_dir().join(format!("workchat-org-{}", std::process::id()));
    let mut people = Vec::new();
    for n in &names {
        people.push(
            WorkChat::sign_in(&tmp.join(n), &server, n, PASSWORD)
                .await
                .expect("sign in"),
        );
    }
    let [it, ana, bo, cy] = &people[..] else {
        panic!("four accounts")
    };
    let (i, a, b, c) = (it.me(), ana.me(), bo.me(), cy.me());

    // Before the first Admin signs in there is no organization room.
    assert!(!ana.ensure_org(&i).await.unwrap());
    assert!(ana.act("request", &args(&[&b])).await.is_err());
    // The first Admin makes it; everyone else joins it.
    assert!(it.ensure_org(&i).await.unwrap());
    for p in [ana, bo, cy] {
        assert!(p.ensure_org(&i).await.unwrap());
    }
    assert_eq!(it.role_of(&i).await.unwrap(), Role::Admin);
    assert_eq!(it.role_of(&a).await.unwrap(), Role::User);
    eprintln!("admins: {:?}", it.admins().await.unwrap());

    // A User can't give roles or change the look; the server itself
    // refuses the look.
    assert!(ana.set_role(&a, Role::Admin).await.is_err());
    let mut look = std::collections::BTreeMap::new();
    look.insert("theme".to_string(), serde_json::json!("dark"));
    let err = ana.set_org_look(&look).await.unwrap_err();
    eprintln!("Ana's look: {err}");
    assert_eq!(err.to_string(), "Your organization's admin chooses the look.");

    // Roles.
    it.set_role(&a, Role::Admin).await.expect("it makes Ana Admin");
    assert_eq!(bo.role_of(&a).await.unwrap(), Role::Admin);
    ana.set_role(&b, Role::Admin).await.expect("Ana makes Bo Admin");
    let err = ana.set_role(&b, Role::User).await.unwrap_err();
    eprintln!("Ana lowers Bo: {err}");
    it.set_role(&b, Role::User).await.expect("the first Admin lowers Bo");
    assert_eq!(cy.role_of(&b).await.unwrap(), Role::User);
    assert!(it.set_role(&i, Role::User).await.is_err(), "first Admin stays");
    ana.set_role(&a, Role::User).await.expect("Ana steps down");
    assert_eq!(it.role_of(&a).await.unwrap(), Role::User);

    // The look: the Admin saves it, everyone reads it.
    it.set_org_look(&look).await.expect("it saves the look");
    assert_eq!(cy.org_look().await.unwrap(), Some(look.clone()));

    // The directory: everyone is in everyone's contacts.
    settle(&[it, ana, bo, cy]).await;
    let dir: Vec<String> = bo.book().await.unwrap().network.into_iter().map(|(id, _)| id).collect();
    eprintln!("Bo's directory: {dir:?}");
    for p in [&i, &a, &c] {
        assert!(dir.contains(p), "{p} in the directory");
    }

    // Bo writes to Cy straight away: the chat starts, Cy's computer joins
    // it by itself and reads the message (sent before Cy joined).
    bo.act("start-chat", &args(&[&c])).await.expect("start chat");
    bo.sync(0).await.expect("sync");
    assert_eq!(bo.book().await.unwrap().contact(&c).unwrap().state, ContactState::Accepted);
    bo.act("send", &args(&["direct", &c, "Hello Cy"])).await.expect("send");
    for _ in 0..3 {
        settle(&[bo, cy]).await;
        cy.book().await.unwrap();
    }
    let seen: Vec<_> = cy
        .book()
        .await
        .unwrap()
        .conversation(&Conversation::Direct(b.clone()))
        .into_iter()
        .map(|m| m.text.clone())
        .collect();
    assert_eq!(seen, ["Hello Cy"]);
    cy.act("send", &args(&["direct", &b, "Hi Bo"])).await.expect("reply");
    settle(&[bo, cy]).await;
    let seen: Vec<_> = bo
        .book()
        .await
        .unwrap()
        .conversation(&Conversation::Direct(c.clone()))
        .into_iter()
        .map(|m| m.text.clone())
        .collect();
    assert_eq!(seen, ["Hello Cy", "Hi Bo"]);

    // A look-alike chat for two other people is turned down.
    let fake = format!("{} {} {}", meridian_workchat::org::PAIR_MARK, b, c);
    ana.act("create-room", &args(&[&fake, &c])).await.expect("room");
    for _ in 0..2 {
        settle(&[ana, cy]).await;
        cy.book().await.unwrap();
    }
    let cys = cy.book().await.unwrap();
    assert!(cys.invitations.is_empty() && cys.rooms.is_empty(), "{cys:?}");

    // Only an Admin removes someone, from the whole organization.
    let err = ana.act("remove", &args(&[&c])).await.unwrap_err();
    eprintln!("Ana removes Cy: {err}");
    assert!(it.act("remove", &args(&[&i])).await.is_err(), "not yourself");
    it.act("remove", &args(&[&a])).await.expect("it removes Ana");
    settle(&[it, ana, cy]).await;
    assert!(!ana.ensure_org(&i).await.unwrap(), "Ana can't come back");
    assert!(!cy.book().await.unwrap().network.iter().any(|(id, _)| *id == a));
    eprintln!("ALL GOOD");
    let _ = std::fs::remove_dir_all(&tmp);
}

/// Handing the first-Admin role to someone else (D78). Needs a chat server
/// with no organization room yet and four fresh accounts named in
/// WORKCHAT_HANDOVER, e.g. `ann,bea,cal,dex`: Ann is the first Admin, then
/// Bea, then Ann again.
#[tokio::test]
#[ignore]
async fn first_admin_handover() {
    use meridian_workchat::Role;
    let server = std::env::var("WORKCHAT_SERVER").expect("WORKCHAT_SERVER");
    let names = std::env::var("WORKCHAT_HANDOVER").expect("WORKCHAT_HANDOVER");
    let names: Vec<&str> = names.split(',').collect();
    let tmp = std::env::temp_dir().join(format!("workchat-handover-{}", std::process::id()));
    let mut people = Vec::new();
    for n in &names {
        people.push(
            WorkChat::sign_in(&tmp.join(n), &server, n, PASSWORD)
                .await
                .expect("sign in"),
        );
    }
    let [ann, bea, cal, dex] = &people[..] else {
        panic!("four accounts")
    };
    let (a, b, c, d) = (ann.me(), bea.me(), cal.me(), dex.me());

    // Ann is the first Admin: Cal becomes an Admin, the look is set, Dex
    // is removed.
    assert!(ann.ensure_org(&a).await.unwrap());
    for p in [bea, cal, dex] {
        assert!(p.ensure_org(&a).await.unwrap());
    }
    ann.set_role(&c, Role::Admin).await.expect("Cal Admin");
    let mut look = std::collections::BTreeMap::new();
    look.insert("theme".to_string(), serde_json::json!("dark"));
    ann.set_org_look(&look).await.expect("look");
    ann.act("remove", &args(&[&d])).await.expect("remove Dex");
    settle(&[ann, bea, cal, dex]).await;
    let first_room = ann.org_room().await.unwrap();

    // IT names Bea. Her computer makes a fresh organization room.
    assert!(bea.ensure_org(&b).await.unwrap());
    let second_room = bea.org_room().await.unwrap();
    assert_ne!(first_room, second_room);
    let admins = bea.admins().await.unwrap();
    eprintln!("after the handover: {admins:?}");
    assert_eq!(admins.get(&b), Some(&true), "Bea is first Admin");
    assert_eq!(admins.get(&a), Some(&false), "Ann is still an Admin");
    assert_eq!(admins.get(&c), Some(&false), "Cal is still an Admin");
    settle(&[ann, bea, cal, dex]).await;
    // Everyone else's computer moves by itself; Dex stays removed.
    for p in [ann, cal] {
        assert!(p.ensure_org(&b).await.unwrap());
        assert_eq!(p.org_room().await.unwrap(), second_room);
    }
    assert_eq!(cal.org_look().await.unwrap(), Some(look.clone()));
    assert!(!dex.ensure_org(&b).await.unwrap(), "Dex stays removed");
    // Bea can now lower Ann, which nobody could do before.
    bea.set_role(&a, Role::User).await.expect("Bea lowers Ann");
    assert_eq!(cal.role_of(&a).await.unwrap(), Role::User);
    assert!(bea.ensure_org(&b).await.unwrap());
    assert_eq!(
        bea.org_room().await.unwrap(),
        second_room,
        "Bea keeps her room"
    );

    // IT names Ann again: a third room, with what Bea's held.
    settle(&[ann, bea, cal]).await;
    assert!(ann.ensure_org(&a).await.unwrap());
    let third_room = ann.org_room().await.unwrap();
    assert!(third_room != first_room && third_room != second_room);
    let admins = ann.admins().await.unwrap();
    eprintln!("handed back: {admins:?}");
    assert_eq!(admins.get(&a), Some(&true));
    assert_eq!(admins.get(&b), Some(&false));
    assert_eq!(admins.get(&c), Some(&false));
    settle(&[ann, bea, cal]).await;
    for p in [bea, cal] {
        assert!(p.ensure_org(&a).await.unwrap());
        assert_eq!(p.org_room().await.unwrap(), third_room);
    }
    assert!(!dex.ensure_org(&a).await.unwrap(), "Dex stays removed");
    eprintln!("ALL GOOD");
    let _ = std::fs::remove_dir_all(&tmp);
}
