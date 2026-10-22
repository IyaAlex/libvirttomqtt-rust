use std::io::Read;
use std::process::Command;

pub struct VM {
    pub name: String,
    pub is_running: bool,
}

pub fn get_libvirt_vms(
    session: &ssh2::Session,
    ignored: &[String],
) -> Result<Vec<VM>, Box<dyn std::error::Error>> {
    let mut channel = session.channel_session()?;

    channel.exec("LC_ALL=C sudo virsh list --all")?;
    let mut s = String::new();
    channel.read_to_string(&mut s)?;

    parse_virsh_output(&s, ignored)
}

pub fn get_libvirt_vms_local(
    use_sudo: bool,
    ignored: &[String],
) -> Result<Vec<VM>, Box<dyn std::error::Error>> {
    let mut cmd = if use_sudo {
        let mut c = Command::new("sudo");
        c.arg("virsh").arg("list").arg("--all");
        c
    } else {
        let mut c = Command::new("virsh");
        c.arg("list").arg("--all");
        c
    };
    cmd.env("LC_ALL", "C");
    let output = cmd.output()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("virsh failed: {}", stderr).into());
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_virsh_output(&stdout, ignored)
}

fn parse_virsh_output(s: &str, ignored: &[String]) -> Result<Vec<VM>, Box<dyn std::error::Error>> {
    let mut vms = Vec::new();
    for line in s.lines().skip(2) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 2 {
            let name = parts[1].to_string();

            if ignored.contains(&name) {
                continue;
            }

            vms.push(VM {
                name,
                is_running: parts.last() == Some(&"running"),
            });
        }
    }
    Ok(vms)
}
