mod client;
mod config;
mod discover;
mod router;

pub use config::{ApiKind, ModelEndpoint, ModelsConfig};
pub use discover::{
    LlamacppScanReport, detect_llama_cli, parse_host_port_from_base_url, scan_offline_llamacpp,
};
pub use router::{LlmRouter, LlmRouterResult};
