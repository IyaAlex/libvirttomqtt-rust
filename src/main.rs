use serde::{Deserialize, Serialize};
use ssh2::Session;
use std::io::Read;
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;
use tokio::time::sleep;
use rumqttc::{AsyncClient, MqttOptions, QoS, Event, Packet};

#[derive(Deserialize, Clone)]
struct Config {
    ssh: SshConfig,
    mqtt: MqttConfig,
    bridge: BridgeConfig,
}

#[derive(Deserialize, Clone)]
struct SshConfig {
    host: String,
    user: String,
    key_path: String,
}

#[derive(Deserialize, Clone)]
struct MqttConfig {
    broker: String,
    port: u16,
    topic_prefix: String,
    user: String,
}

#[derive(Deserialize, Clone)]
struct BridgeConfig {
    name: String,
    #[serde(default)] // Si absent du .toml, crée un Vec vide par défaut
    ignored_vms: Vec<String>,
}

struct VM {
    name: String,
    is_running: bool,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 1. Chargement de la configuration
    let config_str = std::fs::read_to_string("config.toml")
        .expect("Impossible de lire config.toml");
    let config: Config = toml::from_str(&config_str)?;

    // 2. Configuration MQTT
    let mut mqttoptions = MqttOptions::new(&config.mqtt.user, &config.mqtt.broker, config.mqtt.port);
    mqttoptions.set_keep_alive(Duration::from_secs(5));
    
    // Si le programme crash, le broker envoie ce message automatiquement
    mqttoptions.set_last_will(
        rumqttc::LastWill::new(
           "libvirt2mqtt/status", 
           "offline", 
           QoS::AtLeastOnce, 
           true
        )
    );

    let (client, mut eventloop) = AsyncClient::new(mqttoptions, 10);

    // 3. Clone pour la boucle d'écoute des commandes
    let client_clone = client.clone();
    let ssh_config_clone = config.ssh.clone();

        tokio::spawn(async move {
        println!("[MQTT] Récepteur de commandes activé. En attente de messages...");
        loop {
            match eventloop.poll().await {
                Ok(notification) => {
                    match notification {
                        // On log TOUS les messages entrants pour voir ce qui arrive
                        Event::Incoming(Packet::Publish(msg)) => {
                            let topic = msg.topic.clone();
                            let payload = String::from_utf8_lossy(&msg.payload).to_uppercase();
                            let payload = payload.trim();
                            
                            println!("[DEBUG MQTT] Message reçu ! Topic: '{}' | Payload: '{}'", topic, payload);

                            if topic.ends_with("/set") {
                                // Extraction du nom de la VM (tout ce qui est entre le préfixe et /set)
                                // Exemple: libvirt2mqtt-butters/Ma_VM/set -> Ma_VM
                                let vm_name = topic
                                    .strip_prefix(&format!("{}/", ssh_config_clone.user)) // Tentative de strip prefix
                                    .unwrap_or(&topic)
                                    .split('/')
                                    .nth(1) 
                                    .unwrap_or("");

                                // Si le split simple échoue, on tente une approche plus directe
                                let parts: Vec<&str> = topic.split('/').collect();
                                let detected_vm = if parts.len() >= 3 { parts[1] } else { "" };

                                if !detected_vm.is_empty() {
                                    let cmd = if payload == "ON" { "start" } else { "shutdown" };
                                    println!("[Action] {} sur la VM {}", cmd, detected_vm);
                                    
                                    let ssh_config = ssh_config_clone.clone();
                                    let vm_to_run = detected_vm.to_string();
                                    tokio::task::spawn_blocking(move || {
                                        let full_cmd = format!("sudo virsh {} {}", cmd, vm_to_run);
                                        let _ = execute_remote_command(&ssh_config, &full_cmd);
                                    });
                                }
                            }
                        },
                        // On log quand le broker confirme la souscription
                        Event::Incoming(Packet::SubAck(suback)) => {
                            println!("[MQTT] Souscription confirmée par le broker (ID: {:?})", suback.pkid);
                        },
                        // On log les erreurs de connexion entrantes
                        Event::Incoming(Packet::ConnAck(c)) => {
                            println!("[MQTT] Connecté au broker avec succès : {:?}", c.code);
                        },
                        _ => {} // On ignore le reste (PingReq, etc.)
                    }
                },
                Err(e) => {
                    eprintln!("[MQTT] Erreur critique de boucle : {:?}", e);
                    sleep(Duration::from_secs(2)).await;
                }
            }
        }
    });

    // 4. Boucle principale : Monitoring et Discovery
    println!("[SYSTEM] Démarrage du monitoring libvirt...");
    let mut known_vms: Vec<String> = Vec::new();

    loop {
        match connect_ssh(&config.ssh) {
            Ok(session) => {
                if let Ok(vms) = get_libvirt_vms(&session, &config.bridge.ignored_vms) {
                    for vm in vms {
                        // Discovery et Souscription (seulement si nouvelle VM)
                        if !known_vms.contains(&vm.name) {
                            println!("[DISCOVERY] Nouvelle VM détectée : {}", vm.name);
                            
                            // Envoi de la config à Home Assistant
                            publish_discovery(&client, &vm.name, &config.mqtt.topic_prefix, &config.bridge.name).await?;
                            
                            // Calcul du topic de commande
                            let command_topic = format!("{}/{}/set", config.mqtt.topic_prefix, vm.name);
                            
                            // --- LA LIGNE DE LOG CRUCIALE ---
                            println!("[MQTT] Tentative d'abonnement au topic : {}", command_topic);
                            
                            client.subscribe(command_topic, QoS::AtLeastOnce).await?;
                            
                            known_vms.push(vm.name.clone());
                        }

                        // Mise à jour de l'état (ON/OFF)
                        let state = if vm.is_running { "ON" } else { "OFF" };
                        let state_topic = format!("{}/{}/state", config.mqtt.topic_prefix, vm.name);
                        
                        client.publish(state_topic, QoS::AtMostOnce, true, state).await?;
                    }
                }
            }
            Err(e) => {
                eprintln!("[Erreur SSH] Connexion impossible : {}. Vérifiez l'IP ou la clé.", e);
            }
        }
        // On attend 30 secondes avant le prochain scan
        sleep(Duration::from_secs(30)).await;
    }
}

fn connect_ssh(config: &SshConfig) -> Result<Session, Box<dyn std::error::Error>> {
    let tcp = TcpStream::connect_timeout(&format!("{}:22", config.host).parse()?, Duration::from_secs(5))?;
    let mut sess = Session::new()?;
    sess.set_tcp_stream(tcp);
    sess.handshake()?;
    sess.userauth_pubkey_file(&config.user, None, Path::new(&config.key_path), None)?;
    Ok(sess)
}

fn get_libvirt_vms(session: &Session, ignored: &[String]) -> Result<Vec<VM>, Box<dyn std::error::Error>> {
    let mut channel = session.channel_session()?;
    
    channel.exec("sudo virsh list --all")?;
    let mut s = String::new();
    channel.read_to_string(&mut s)?;

    let mut vms = Vec::new();
    for line in s.lines().skip(2) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 2 {
            let name = parts[1].to_string();
            
            // FILTRE : On ignore la VM si son nom est dans la liste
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

// --- Fonction d'exécution SSH améliorée ---
fn execute_remote_command(config: &SshConfig, cmd: &str) -> Result<(), Box<dyn std::error::Error>> {
    let sess = connect_ssh(config)?;
    let mut channel = sess.channel_session()?;
    
    channel.exec(cmd)?;
    
    // TRÈS IMPORTANT : Lire la sortie et attendre la fermeture
    let mut output = String::new();
    channel.read_to_string(&mut output)?;
    channel.wait_close()?;
    
    let exit_status = channel.exit_status()?;
    if exit_status != 0 {
        return Err(format!("La commande a échoué avec le code {}. Sortie : {}", exit_status, output).into());
    }
    
    Ok(())
}

async fn publish_discovery(client: &AsyncClient, name: &str, prefix: &str, bridge_name: &str) -> Result<(), Box<dyn std::error::Error>> {
    let topic = format!("homeassistant/switch/{}_{}/config", prefix, name);
    let payload = serde_json::json!({
        "name": name,
        "state_topic": format!("{}/{}/state", prefix, name),
        "command_topic": format!("{}/{}/set", prefix, name),
        "payload_on": "ON",
        "payload_off": "OFF",
        "unique_id": format!("{}_{}", bridge_name, name),
        "icon": "mdi:server",
        "device": {
            "identifiers": vec![format!("libvirt_{}", bridge_name)],
            "name": format!("Libvirt - {}", bridge_name),
            "model": "Virtual Machine",
            "manufacturer": "Libvirt2MQTT",
        }
    });
    client.publish(topic, QoS::AtLeastOnce, true, payload.to_string()).await?;
    Ok(())
}
