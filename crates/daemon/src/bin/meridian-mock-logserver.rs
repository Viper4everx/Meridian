//! `meridian-mock-logserver`: a stand-in for the organization's central log
//! server.
//!
//! The blueprint asks for every audit record to be sent at once to a central
//! server, so administrators of one computer cannot erase history. No real
//! server exists yet, so this one stands in: it listens for records (one
//! JSON line each), checks each follows the one before, keeps its own copy,
//! and answers `ok <number>`.
//!
//! It is a stand-in only: no encryption, and it runs on the same computer.
//! See docs/known-gaps.md.
//!
//! ```text
//! meridian-mock-logserver [ADDRESS] [FOLDER]
//!     defaults: 127.0.0.1:5140  /var/lib/meridian-mock-logserver
//! ```

use std::path::{Path, PathBuf};
use std::sync::Arc;

use meridian_audit::{check_next, ChainHead, Record};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::Mutex;

/// The copy kept by the server, and where its chain stands.
struct Copy {
    file: PathBuf,
    problems: PathBuf,
    head: Option<ChainHead>,
}

impl Copy {
    fn open(dir: &Path) -> anyhow::Result<Self> {
        std::fs::create_dir_all(dir)?;
        let file = dir.join("received.jsonl");
        let head = std::fs::read_to_string(&file)
            .ok()
            .and_then(|text| text.lines().rev().find_map(|l| Record::from_line(l).ok()))
            .map(|r| ChainHead {
                seq: r.seq,
                hash: r.hash,
            });
        Ok(Self {
            file,
            problems: dir.join("problems.log"),
            head,
        })
    }

    /// Stores one record. Problems are noted, never hidden: the record is
    /// kept anyway, because the server's job is to keep everything.
    fn receive(&mut self, record: &Record, line: &str) -> anyhow::Result<()> {
        use std::io::Write;
        if let Some(head) = &self.head {
            if let Err(problem) = check_next(head, record) {
                let note = format!(
                    "{} record {}: does not follow record {}: {problem:?}\n",
                    meridian_audit::time::format_utc(meridian_audit::time::now_secs()),
                    record.seq,
                    head.seq
                );
                eprint!("{note}");
                std::fs::OpenOptions::new()
                    .append(true)
                    .create(true)
                    .open(&self.problems)?
                    .write_all(note.as_bytes())?;
            }
        }
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&self.file)?;
        file.write_all(line.as_bytes())?;
        file.write_all(b"\n")?;
        file.sync_data()?;
        self.head = Some(ChainHead {
            seq: record.seq,
            hash: record.hash.clone(),
        });
        Ok(())
    }
}

async fn serve(stream: tokio::net::TcpStream, copy: Arc<Mutex<Copy>>) -> anyhow::Result<()> {
    let (read_half, mut write_half) = stream.into_split();
    let mut lines = BufReader::new(read_half).lines();
    while let Some(line) = lines.next_line().await? {
        let Ok(record) = Record::from_line(&line) else {
            write_half.write_all(b"error not a record\n").await?;
            continue;
        };
        copy.lock().await.receive(&record, &line)?;
        // Only confirmed once it is on disk here.
        write_half
            .write_all(format!("ok {}\n", record.seq).as_bytes())
            .await?;
    }
    Ok(())
}

async fn run(address: &str, dir: &Path) -> anyhow::Result<()> {
    let copy = Arc::new(Mutex::new(Copy::open(dir)?));
    let listener = tokio::net::TcpListener::bind(address).await?;
    eprintln!(
        "stand-in central log server listening on {address}, keeping records in {}",
        dir.display()
    );
    loop {
        let (stream, peer) = listener.accept().await?;
        let copy = Arc::clone(&copy);
        tokio::spawn(async move {
            if let Err(err) = serve(stream, copy).await {
                eprintln!("connection from {peer}: {err}");
            }
        });
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let address = args
        .first()
        .map_or("127.0.0.1:5140", String::as_str)
        .to_string();
    let dir = PathBuf::from(
        args.get(1)
            .map_or("/var/lib/meridian-mock-logserver", String::as_str),
    );
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(anyhow::Error::from)
        .and_then(|rt| rt.block_on(run(&address, &dir)));
    if let Err(err) = result {
        eprintln!("meridian-mock-logserver: {err:#}");
        std::process::exit(1);
    }
}
