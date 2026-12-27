#[tokio::main]
async fn main() -> anyhow::Result<()> {
    agent_harness::run_cli().await
}
