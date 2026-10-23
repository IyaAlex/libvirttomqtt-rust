# libvirt2mqtt

Bridge between [Libvirt](https://libvirt.org/) (KVM/QEMU virtual machines) and [MQTT](https://mqtt.org/), with automatic [Home Assistant](https://www.home-assistant.io/) discovery.

Monitors VM state (running/stopped) and exposes MQTT topics to start or shutdown VMs remotely.

## Credits

- **Created by**: Gemini
- **Maintained by**: Qwen 3.6-35b-a3b
- **Fully vibecoded**
- 
## Features

- **VM monitoring** — polls `virsh list --all` every 30 seconds and publishes state to MQTT
- **Home Assistant auto-discovery** — registers each VM as a `switch` entity on startup
- **Remote control** — subscribe to `{prefix}/{vm_name}/set` with `ON`/`OFF` to start/shutdown VMs
- **SSH mode** — connect to a remote Libvirt host via SSH key authentication
- **Local mode** — run directly on the hypervisor and execute `virsh` locally
- **systemd service** — unit file included for persistent installations

## Configuration

Copy `config.toml` to your desired location and edit:

```toml
[local]
enabled = true          # run virsh locally (requires libvirt-client)
use_sudo = true         # prefix commands with sudo

[ssh]
host = "192.168.3.253"  # remote hypervisor IP
user = "homeassistant"
key_path = "id_rsa"     # path to SSH private key

[mqtt]
broker = "192.168.2.254"
port = 1883
topic_prefix = "libvirt2mqtt-prchaos"
user = "libvirt2mqtt"

[bridge]
name = "PrChaos"        # bridge identifier (used in Home Assistant device info)
ignored_vms = [""]      # VM names to skip
```

### Configuration modes

| Condition | Behavior |
|---|---|
| `local.enabled = true` | Queries `virsh` locally |
| `local.enabled = false` + `[ssh]` configured | Queries `virsh` on the remote host via SSH |
| `local.enabled = false` + no SSH config | Skips VM listing (logs error) |

### MQTT topics

| Topic | Direction | Payload | Description |
|---|---|---|---|
| `{prefix}/{vm}/state` | Publish | `ON` / `OFF` | Current VM state |
| `{prefix}/{vm}/set` | Subscribe | `ON` / `OFF` | Command to start / shutdown VM |
| `libvirt2mqtt/status` | Publish | `online` / `offline` | Bridge health (via LastWill) |

## Building

```bash
cargo build --release
```

### Dependencies (Debian/Ubuntu)

```bash
sudo apt-get install pkg-config libssl-dev libssh2-1-dev cmake
```

### Dependencies (Fedora/RHEL)

```bash
sudo dnf install pkgconfig openssl-devel libssh2-devel cmake
```

## Running

### Directly

```bash
# Place config at the default path
sudo mkdir -p /etc/libvirt2mqtt
sudo cp config.toml /etc/libvirt2mqtt/config.toml

# Run the binary
sudo ./target/release/libvirt2mqtt
```

### With systemd

```bash
sudo cp libvirt2mqtt.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now libvirt2mqtt
sudo journalctl -u libvirt2mqtt -f
```

## Home Assistant

After the bridge starts, Home Assistant will auto-discover each VM as a switch under the device `Libvirt - {bridge_name}`. No manual `configuration.yaml` entries needed.

## Architecture

```
┌───────────────┐     virsh list    ┌───────────┐
│  libvirt2mqtt ├──────────────────►│ virsh     │
│  (this app)   │                   │ (local/   │
│               │◄──────────────────│  remote)  │
│               │                   └───────────┘
│  polls every  │
│  30 seconds   │
└───────┬───────┘
        │ MQTT
        ▼
┌───────────────┐     ON/OFF commands
│   MQTT broker │◄──────────────────
│               │───────────────────►  state updates
└───────┬───────┘
        │
        ▼
┌───────────────┐
│ Home Assistant│  (auto-discovery)
└───────────────┘
```

## License

MIT
