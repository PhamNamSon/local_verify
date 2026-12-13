use anyhow::{Context, Result, bail};

use std::io::{BufRead, BufReader, Read, Write};
use std::net::Shutdown;
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread;
use std::time::Duration;

const IO_TIMEOUT: Duration = Duration::from_secs(2);

fn socket_address() -> Result<SocketAddr> {
    let uid = unsafe { libc::geteuid() };

    Ok(SocketAddr::from_abstract_name(
        format!("local-verify-{uid}").as_bytes(),
    )?)
}

fn connect() -> Result<UnixStream> {
    Ok(UnixStream::connect_addr(&socket_address()?)?)
}

fn same_user(stream: &UnixStream) -> bool {
    use std::os::fd::AsRawFd;

    let mut credentials: libc::ucred = unsafe { std::mem::zeroed() };

    let mut length = std::mem::size_of::<libc::ucred>() as libc::socklen_t;

    let result = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut credentials as *mut libc::ucred).cast(),
            &mut length,
        )
    };

    result == 0 && credentials.uid == unsafe { libc::geteuid() }
}

// Send a command to the active worker.
fn request(command: &str) -> Result<Option<String>> {
    let mut stream = match connect() {
        Ok(stream) => stream,
        Err(error) => {
            if let Some(io_error) = error.downcast_ref::<std::io::Error>() {
                if matches!(
                    io_error.kind(),
                    std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::NotFound
                ) {
                    return Ok(None);
                }
            }

            return Err(error);
        }
    };

    if !same_user(&stream) {
        bail!("Worker belongs to another user");
    }

    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;

    writeln!(stream, "{command}")?;
    stream.shutdown(Shutdown::Write)?;

    let mut response = String::new();
    stream.read_to_string(&mut response)?;

    Ok(Some(response))
}

// Start a detached background worker.
pub fn start(project_path: &Path) -> Result<()> {
    if request("status")?.is_some() {
        bail!("Local Verify is already running. Use lv status.");
    }

    let executable = std::env::current_exe()?;

    let mut command = Command::new(executable);

    command
        .arg("--worker")
        .arg(project_path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    // Detach from the original terminal.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }

            Ok(())
        });
    }

    let mut child = command
        .spawn()
        .context("Unable to start background worker")?;

    let stdout = child
        .stdout
        .take()
        .context("Unable to read worker response")?;

    let mut response = String::new();

    BufReader::new(stdout).read_line(&mut response)?;

    match response.trim() {
        "READY" => {
            println!("Local Verify started.");
            println!("Project: {}", project_path.display());
            println!("PID: {}", child.id());

            Ok(())
        }
        "BUSY" => {
            let _ = child.wait();

            bail!("Local Verify is already running");
        }
        _ => {
            let _ = child.wait();

            bail!("Background worker failed to start");
        }
    }
}

// Show the current worker status.
pub fn status() -> Result<()> {
    match request("status")? {
        Some(response) => print!("{response}"),
        None => println!("Local Verify is not running."),
    }

    Ok(())
}

pub fn stop(pid: u32) -> Result<()> {
    match request(&format!("stop {pid}"))? {
        Some(response) => {
            if let Some(error) = response.strip_prefix("ERROR: ") {
                bail!("{}", error.trim());
            }

            print!("{response}");
        }

        None => {
            println!("Local Verify is not running.");
        }
    }

    Ok(())
}

pub struct Worker {
    stopped: Arc<AtomicBool>,
}

impl Worker {
    pub fn new(project_path: &Path) -> Result<Self> {
        let listener = match UnixListener::bind_addr(&socket_address()?) {
            Ok(listener) => listener,
            Err(error) => {
                if error.kind() == std::io::ErrorKind::AddrInUse {
                    println!("BUSY");
                    std::io::stdout().flush()?;

                    bail!("Another worker is running");
                }

                return Err(error.into());
            }
        };

        let stopped = Arc::new(AtomicBool::new(false));
        let stop_signal = Arc::clone(&stopped);

        let project = project_path.display().to_string();
        let pid = std::process::id();

        // Handle CLI commands independently of the watcher.
        thread::spawn(move || {
            for connection in listener.incoming() {
                let Ok(mut stream) = connection else {
                    continue;
                };

                if !same_user(&stream) {
                    continue;
                }

                let _ = stream.set_read_timeout(Some(IO_TIMEOUT));

                let _ = stream.set_write_timeout(Some(IO_TIMEOUT));

                let mut command = String::new();

                let result = BufReader::new(&mut stream)
                    .take(128)
                    .read_line(&mut command);

                if result.is_err() {
                    continue;
                }

                match command.trim() {
                    "status" => {
                        let state = if stop_signal.load(Ordering::SeqCst) {
                            "Stopping"
                        } else {
                            "Running"
                        };

                        let _ = writeln!(
                            stream,
                            "Status: {state}\n\
                            Project: {project}\n\
                            PID: {pid}"
                        );
                    }

                    command if command.starts_with("stop ") => {
                        let requested_pid = command
                            .strip_prefix("stop ")
                            .and_then(|value| value.trim().parse::<u32>().ok());

                        if requested_pid == Some(pid) {
                            stop_signal.store(true, Ordering::SeqCst);

                            let _ = writeln!(stream, "Local Verify is stopping.");
                        } else {
                            let _ = writeln!(stream, "ERROR: PID does not match active worker.");
                        }
                    }

                    _ => {
                        let _ = writeln!(stream, "Unknown command");
                    }
                }
            }
        });

        Ok(Self { stopped })
    }

    pub fn ready(&self) -> Result<()> {
        println!("READY");
        std::io::stdout().flush()?;

        Ok(())
    }

    pub fn should_stop(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    pub fn sleep(&self, duration: Duration) {
        let deadline = std::time::Instant::now() + duration;

        while !self.should_stop() {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());

            if remaining.is_zero() {
                break;
            }

            thread::sleep(remaining.min(Duration::from_millis(100)));
        }
    }
}
