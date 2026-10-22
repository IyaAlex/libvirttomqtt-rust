use crate::config::MqttConfig;
use rumqttc::{AsyncClient, EventLoop, LastWill, MqttOptions, QoS};
use std::time::Duration;

pub fn create_mqtt_client(config: &MqttConfig) -> (AsyncClient, EventLoop) {
    let mut mqttoptions = MqttOptions::new(&config.user, &config.broker, config.port);
    mqttoptions.set_keep_alive(Duration::from_secs(5));

    mqttoptions.set_last_will(LastWill::new(
        "libvirt2mqtt/status",
        "offline",
        QoS::AtLeastOnce,
        true,
    ));

    AsyncClient::new(mqttoptions, 10)
}

pub async fn publish_discovery(
    client: &AsyncClient,
    name: &str,
    prefix: &str,
    bridge_name: &str,
) -> Result<(), Box<dyn std::error::Error>> {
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
    client
        .publish(topic, QoS::AtLeastOnce, true, payload.to_string())
        .await?;
    Ok(())
}

pub async fn publish_state(
    client: &AsyncClient,
    name: &str,
    prefix: &str,
    is_running: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let state = if is_running { "ON" } else { "OFF" };
    let state_topic = format!("{}/{}/state", prefix, name);
    client
        .publish(state_topic, QoS::AtMostOnce, true, state)
        .await?;
    Ok(())
}

pub async fn subscribe_to_vm(
    client: &AsyncClient,
    name: &str,
    prefix: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let command_topic = format!("{}/{}/set", prefix, name);
    client.subscribe(command_topic, QoS::AtLeastOnce).await?;
    Ok(())
}

pub fn extract_vm_name_from_topic(topic: &str, _prefix: &str) -> Option<String> {
    if !topic.ends_with("/set") {
        return None;
    }

    let parts: Vec<&str> = topic.split('/').collect();
    if parts.len() >= 3 {
        let vm_name = parts[1];
        if !vm_name.is_empty() {
            return Some(vm_name.to_string());
        }
    }
    None
}
