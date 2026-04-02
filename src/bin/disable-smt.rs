use std::collections::HashMap;

use clap::Parser;
use libredfish::{Endpoint, RedfishClientPool};

#[derive(Parser)]
#[command(about = "Disable SMT/Hyper-Threading on a machine via Redfish")]
struct Args {
    /// BMC hostname or IP address
    #[arg(long, env = "BMC_HOST")]
    host: String,

    /// BMC username
    #[arg(long, env = "BMC_USER")]
    user: String,

    /// BMC password
    #[arg(long, env = "BMC_PASSWORD")]
    password: String,

    /// Reboot the machine after applying the change
    #[arg(long)]
    reboot: bool,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();

    let pool = RedfishClientPool::builder().build()?;
    let endpoint = Endpoint {
        host: args.host,
        port: None,
        user: Some(args.user),
        password: Some(args.password),
    };

    let client = pool.create_client(endpoint).await?;

    // Read current BIOS attributes to find the exact hyper-threading attribute name.
    // The bios() response has top-level keys like "@odata.id", "Attributes", etc.
    // The actual BIOS settings are nested under "Attributes".
    let bios = client.bios().await?;
    let attrs = bios
        .get("Attributes")
        .and_then(|v| v.as_object())
        .ok_or("BIOS response missing 'Attributes' object")?;

    // The attribute name varies by vendor/platform:
    //   SuperMicro AMD: "SMTControl" (values: "Auto", "Disabled")
    //   SuperMicro Intel: "Hyper_Threading_ALL__XXXX" (values: "Enable", "Disable")
    //   Dell: "LogicalProc" (values: "Enabled", "Disabled")
    //   HPE: "ProcSMT" (values: "Enabled", "Disabled")
    let smt_key = attrs
        .keys()
        .find(|k| {
            let lower = k.to_lowercase();
            lower == "smtcontrol"
                || lower == "logicalproc"
                || lower == "procsmt"
                || lower.contains("hyper_threading")
                || lower.contains("hyperthreading")
        })
        .ok_or("Could not find SMT/Hyper-Threading BIOS attribute")?;

    let current = &attrs[smt_key];
    println!("Current: {smt_key} = {current}");

    if current.as_str() == Some("Disabled") || current.as_str() == Some("Disable") {
        println!("SMT/Hyper-Threading is already disabled.");
        return Ok(());
    }

    let mut values = HashMap::new();
    values.insert(smt_key.clone(), serde_json::json!("Disabled"));
    client.set_bios(values).await?;
    println!("Set {smt_key} = \"Disabled\"");

    let pending = client.pending().await?;
    if !pending.is_empty() {
        println!("Pending BIOS changes: {pending:?}");
    }

    if args.reboot {
        println!("Rebooting to apply changes...");
        client
            .power(libredfish::SystemPowerControl::ForceRestart)
            .await?;
        println!("Reboot initiated.");
    } else {
        println!("A reboot is required for the change to take effect. Use --reboot to reboot automatically.");
    }

    Ok(())
}
