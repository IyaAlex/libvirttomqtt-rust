use crate::config::SshConfig;
use ssh2::Session;
use std::io::Read;
use std::net::TcpStream;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

pub fn connect_ssh(config: &SshConfig) -> Result<Session, Box<dyn std::error::Error>> {
    let tcp = TcpStream::connect_timeout(
        &format!("{}:22", config.host).parse()?,
        Duration::from_secs(5),
    )?;
    let mut sess = Session::new()?;
    sess.set_tcp_stream(tcp);
    sess.handshake()?;
    sess.userauth_pubkey_file(&config.user, None, Path::new(&config.key_path), None)?;
    Ok(sess)
}

pub fn execute_remote_command(
    config: &SshConfig,
    cmd: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let sess = connect_ssh(config)?;
    let mut channel = sess.channel_session()?;

    let full_cmd = format!("LC_ALL=C {}", cmd);
    channel.exec(&full_cmd)?;

    let mut output = String::new();
    channel.read_to_string(&mut output)?;
    channel.wait_close()?;

    let exit_status = channel.exit_status()?;
    if exit_status != 0 {
        return Err(format!(
            "La commande a échoué avec le code {}. Sortie : {}",
            exit_status, output
        )
        .into());
    }

    Ok(())
}

pub fn execute_local_command(use_sudo: bool, cmd: &str) -> Result<(), Box<dyn std::error::Error>> {
    let mut command = if use_sudo {
        let mut c = Command::new("sudo");
        let parts: Vec<&str> = cmd.split_whitespace().collect();
        for part in &parts {
            c.arg(part);
        }
        c
    } else {
        let mut c = Command::new("bash");
        c.arg("-c").arg(&format!("LC_ALL=C {}", cmd));
        c
    };
    command.env("LC_ALL", "C");

    let output = command.output()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "La commande a échoué (code {:?}). Sortie : {}, Erreur : {}",
            output.status.code(),
            String::from_utf8_lossy(&output.stdout),
            stderr
        )
        .into());
    }

    Ok(())
}
