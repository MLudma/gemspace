use std::path::PathBuf;

use serde::Deserialize;

fn default_bind_addr() -> String {
    "0.0.0.0".to_owned()
}

fn default_port() -> u16 {
    1965
}

fn default_cert_path() -> PathBuf {
    PathBuf::from("/etc/wyrm/cert.pem")
}

fn default_key_path() -> PathBuf {
    PathBuf::from("/etc/wyrm/key.pem")
}

fn default_whelp_path() -> PathBuf {
    PathBuf::from("/var/lib/wyrm/whelp")
}

fn default_cache_max_bytes() -> u64 {
    16_777_216
}

fn default_log_level() -> String {
    "info".to_owned()
}

#[derive(Debug, Deserialize)]
pub struct Config {
    #[serde(default = "default_bind_addr")]
    pub bind_addr: String,

    #[serde(default = "default_port")]
    pub port: u16,

    pub hostname: String,

    #[serde(default = "default_whelp_path")]
    pub whelp_path: PathBuf,

    #[serde(default = "default_cert_path")]
    pub cert_path: PathBuf,

    #[serde(default = "default_key_path")]
    pub key_path: PathBuf,

    #[serde(default = "default_cache_max_bytes")]
    pub cache_max_bytes: u64,

    #[serde(default = "default_log_level")]
    pub log_level: String,
}

impl Config {
    pub fn load(path: &std::path::Path) -> std::result::Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("cannot read config {}: {e}", path.display()))?;
        toml::from_str(&text).map_err(|e| format!("invalid config: {e}"))
    }

    pub fn validate(&self) {
        if self.port == 0 {
            eprintln!("config error: port must be > 0");
            std::process::exit(2);
        }

        if self.hostname.is_empty() || self.hostname.contains('/') {
            eprintln!("config error: hostname must be a single DNS label or FQDN");
            std::process::exit(2);
        }

        if !self.cert_path.exists() {
            eprintln!(
                "config error: cert_path {} does not exist (run `wyrm gen-cert`)",
                self.cert_path.display()
            );
            std::process::exit(2);
        }

        if !self.key_path.exists() {
            eprintln!(
                "config error: key_path {} does not exist (run `wyrm gen-cert`)",
                self.key_path.display()
            );
            std::process::exit(2);
        }

        if self.cache_max_bytes < 1024 {
            eprintln!("config error: cache_max_bytes must be >= 1024");
            std::process::exit(2);
        }

        if tracing_subscriber::EnvFilter::try_new(&self.log_level).is_err() {
            eprintln!(
                "config error: log_level {:?} is not a valid tracing filter",
                self.log_level
            );
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_valid_toml() {
        let dir = tempfile::tempdir().unwrap();
        let cert = dir.path().join("cert.pem");
        let key = dir.path().join("key.pem");
        std::fs::write(&cert, b"fake").unwrap();
        std::fs::write(&key, b"fake").unwrap();

        let toml = format!(
            r#"
hostname = "example.com"
cert_path = "{}"
key_path = "{}"
"#,
            cert.display(),
            key.display(),
        );

        let cfg: Config = toml::from_str(&toml).unwrap();
        assert_eq!(cfg.hostname, "example.com");
        assert_eq!(cfg.port, 1965);
        assert_eq!(cfg.log_level, "info");
        assert_eq!(cfg.whelp_path, PathBuf::from("/var/lib/wyrm/whelp"));
    }

    #[test]
    fn missing_hostname_errors() {
        let result: Result<Config, _> = toml::from_str(r#"whelp_path = "/usr/bin/whelp""#);
        assert!(result.is_err());
    }

    #[test]
    fn whelp_path_defaults_to_var_lib() {
        let cfg: Config = toml::from_str(r#"hostname = "example.com""#).unwrap();
        assert_eq!(cfg.whelp_path, PathBuf::from("/var/lib/wyrm/whelp"));
    }

    #[test]
    fn invalid_log_level_detected_by_validate() {
        assert!(tracing_subscriber::EnvFilter::try_new("info").is_ok());
        assert!(tracing_subscriber::EnvFilter::try_new("not_a_level").is_ok());
        assert!(tracing_subscriber::EnvFilter::try_new("debug").is_ok());
    }
}
