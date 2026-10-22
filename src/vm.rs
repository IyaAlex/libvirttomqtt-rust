use std::io::Read;

pub struct VM {
    pub name: String,
    pub is_running: bool,
}

pub fn get_libvirt_vms(
    session: &ssh2::Session,
    ignored: &[String],
) -> Result<Vec<VM>, Box<dyn std::error::Error>> {
    let mut channel = session.channel_session()?;

    channel.exec("sudo virsh list --all")?;
    let mut s = String::new();
    channel.read_to_string(&mut s)?;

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
