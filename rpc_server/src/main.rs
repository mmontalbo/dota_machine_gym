use tracing::warn;

use dota_machine_gym_server::{run_server, ServerConfig};

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_target(false)
        .init();

    let config = ServerConfig::from_env();

    if let Err(err) = run_server(config).await {
        warn!(error = %err, "rpc server exited with error");
    }
}
