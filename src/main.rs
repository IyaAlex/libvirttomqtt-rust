mod config;
mod mqtt;
mod ssh;
mod vm;

use config::load_config;
use mqtt::{create_mqtt_client, publish_discovery, publish_state, subscribe_to_vm};
use ssh::execute_local_command;
use vm::get_libvirt_vms_local;

use rumqttc::{Event, Packet};
use std::time::Duration;
use tokio::time::sleep;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 1. Chargement de la configuration
    let config = load_config("/etc/libvirt2mqtt/config.toml")?;

    // 2. Configuration MQTT
    let (client, mut eventloop) = create_mqtt_client(&config.mqtt);

    // 3. Clone pour la boucle d'écoute des commandes
    let _client_clone = client.clone();
    let ssh_config_clone = config.ssh.clone();
    let prefix_clone = config.mqtt.topic_prefix.clone();
    let use_sudo = config.local.use_sudo;

    tokio::spawn(async move {
        println!("[MQTT] Récepteur de commandes activé. En attente de messages...");
        loop {
            match eventloop.poll().await {
                Ok(notification) => match notification {
                    Event::Incoming(Packet::Publish(msg)) => {
                        let topic = msg.topic.clone();
                        let payload = String::from_utf8_lossy(&msg.payload).to_uppercase();
                        let payload = payload.trim();

                        println!(
                            "[DEBUG MQTT] Message reçu ! Topic: '{}' | Payload: '{}'",
                            topic, payload
                        );

                        if topic.ends_with("/set") {
                            if let Some(detected_vm) =
                                mqtt::extract_vm_name_from_topic(&topic, &prefix_clone)
                            {
                                let cmd = if payload == "ON" { "start" } else { "shutdown" };
                                println!("[Action] {} sur la VM {}", cmd, detected_vm);

                                if config.local.enabled {
                                    let full_cmd = if use_sudo {
                                        format!("sudo virsh {} {}", cmd, detected_vm)
                                    } else {
                                        format!("virsh {} {}", cmd, detected_vm)
                                    };
                                    tokio::task::spawn_blocking(move || {
                                        let _ = execute_local_command(use_sudo, &full_cmd);
                                    });
                                } else {
                                    let ssh_config = ssh_config_clone.clone();
                                    let vm_to_run = detected_vm.to_string();
                                    tokio::task::spawn_blocking(move || {
                                        let full_cmd = format!("sudo virsh {} {}", cmd, vm_to_run);
                                        let _ = ssh::execute_remote_command(&ssh_config, &full_cmd);
                                    });
                                }
                            }
                        }
                    }
                    Event::Incoming(Packet::SubAck(suback)) => {
                        println!(
                            "[MQTT] Souscription confirmée par le broker (ID: {:?})",
                            suback.pkid
                        );
                    }
                    Event::Incoming(Packet::ConnAck(c)) => {
                        println!("[MQTT] Connecté au broker avec succès : {:?}", c.code);
                    }
                    _ => {}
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
        let vms = if config.local.enabled || !config.ssh.is_configured() {
            match get_libvirt_vms_local(config.local.use_sudo, &config.bridge.ignored_vms) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("[Erreur locale] Impossible de lister les VM : {}", e);
                    Vec::new()
                }
            }
        } else {
            match ssh::connect_ssh(&config.ssh) {
                Ok(session) => match vm::get_libvirt_vms(&session, &config.bridge.ignored_vms) {
                    Ok(v) => v,
                    Err(e) => {
                        eprintln!("[Erreur SSH] Impossible de lister les VM : {}", e);
                        Vec::new()
                    }
                },
                Err(e) => {
                    eprintln!(
                        "[Erreur SSH] Connexion impossible : {}. Vérifiez l'IP ou la clé.",
                        e
                    );
                    Vec::new()
                }
            }
        };

        for vm in vms {
            if !known_vms.contains(&vm.name) {
                println!("[DISCOVERY] Nouvelle VM détectée : {}", vm.name);

                publish_discovery(
                    &client,
                    &vm.name,
                    &config.mqtt.topic_prefix,
                    &config.bridge.name,
                )
                .await?;

                subscribe_to_vm(&client, &vm.name, &config.mqtt.topic_prefix).await?;

                println!(
                    "[MQTT] Tentative d'abonnement au topic : {}/{}/set",
                    config.mqtt.topic_prefix, vm.name
                );

                known_vms.push(vm.name.clone());
            }

            publish_state(&client, &vm.name, &config.mqtt.topic_prefix, vm.is_running).await?;
        }
        sleep(Duration::from_secs(30)).await;
    }
}
