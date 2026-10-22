use serde::Deserialize;

#[derive(Deserialize, Clone)]
pub struct Config {
    pub ssh: SshConfig,
    pub mqtt: MqttConfig,
    pub bridge: BridgeConfig,
}

#[derive(Deserialize, Clone)]
pub struct SshConfig {
    pub host: String,
    pub user: String,
    pub key_path: String,
}

#[derive(Deserialize, Clone)]
pub struct MqttConfig {
    pub broker: String,
    pub port: u16,
    pub topic_prefix: String,
    pub user: String,
}

#[derive(Deserialize, Clone)]
pub struct BridgeConfig {
    pub name: String,
    #[serde(default)]
    pub ignored_vms: Vec<String>,
}

pub fn load_config(path: &str) -> Result<Config, Box<dyn std::error::Error>> {
    let config_str = std::fs::read_to_string(path).expect("Impossible de lire config.toml");
    let config: Config = toml::from_str(&config_str)?;
    Ok(config)
}
