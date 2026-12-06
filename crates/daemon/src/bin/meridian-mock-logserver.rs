//! `meridian-mock-logserver`: a stand-in for the organization's central log
//! server.
//!
//! The blueprint asks for every audit record to be sent at once to a central
//! server, so administrators of one computer cannot erase history. Each
//! organization runs its own (D17); this one stands in for it on the same
//! computer. It speaks the same standard a real one does (D72): syslog
//! messages over an encrypted connection (Syslog over TLS, RFC 5425). It
//! checks each record follows the one before and keeps its own copy.
//!
//! Its certificate (`cert.pem`, `key.pem` in its folder) is made by its
//! service the first time it starts.
//!
//! ```text
//! meridian-mock-logserver [ADDRESS] [FOLDER]
//!     defaults: 127.0.0.1:5140  /var/lib/meridian-mock-logserver
//! ```

use std::path::{Path, PathBuf};
use std::sync::Arc;

use meridian_audit::syslog::{self, Deframer};
use meridian_audit::{check_next, ChainHead, Record};
use tokio::io::AsyncReadExt;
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

async fn serve<S>(mut stream: S, copy: Arc<Mutex<Copy>>) -> anyhow::Result<()>
where
    S: tokio::io::AsyncRead + Unpin,
{
    let mut frames = Deframer::default();
    let mut buffer = vec![0_u8; 16 * 1024];
    loop {
        let n = stream.read(&mut buffer).await?;
        if n == 0 {
            return Ok(());
        }
        let messages = frames
            .push(&buffer[..n])
            .map_err(|_| anyhow::anyhow!("not syslog over TLS framing"))?;
        for message in messages {
            let Some(line) = syslog::record_line(&message) else {
                eprintln!("a message without a Meridian record: {message:.80}");
                continue;
            };
            match Record::from_line(line) {
                Ok(record) => copy.lock().await.receive(&record, line)?,
                Err(err) => eprintln!("not a record ({err}): {line:.80}"),
            }
        }
    }
}

fn tls_acceptor(dir: &Path) -> anyhow::Result<tokio_rustls::TlsAcceptor> {
    use rustls::pki_types::pem::PemObject;
    use rustls::pki_types::{CertificateDer, PrivateKeyDer};
    let certs =
        CertificateDer::pem_file_iter(dir.join("cert.pem"))?.collect::<Result<Vec<_>, _>>()?;
    let key = PrivateKeyDer::from_pem_file(dir.join("key.pem"))?;
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(certs, key)?;
    Ok(tokio_rustls::TlsAcceptor::from(Arc::new(config)))
}

async fn run(address: &str, dir: &Path) -> anyhow::Result<()> {
    let copy = Arc::new(Mutex::new(Copy::open(dir)?));
    let acceptor = tls_acceptor(dir)?;
    let listener = tokio::net::TcpListener::bind(address).await?;
    eprintln!(
        "stand-in central log server (syslog over TLS) listening on {address}, keeping records in {}",
        dir.display()
    );
    loop {
        let (tcp, peer) = listener.accept().await?;
        let copy = Arc::clone(&copy);
        let acceptor = acceptor.clone();
        tokio::spawn(async move {
            let result = match acceptor.accept(tcp).await {
                Ok(stream) => serve(stream, copy).await,
                Err(err) => Err(err.into()),
            };
            if let Err(err) = result {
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
