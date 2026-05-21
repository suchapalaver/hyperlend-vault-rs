use alloy_primitives::{hex, Address};
use anyhow::{Context, Result};
use clap::Parser;
use hyperlend_rust_example::{
    format_signed_units, format_units, load_hyperlend_report, parse_hype_usdc_price,
    parse_price_override, HyperlendConfig, HYPERLEND_DATA_PROVIDER, HYPERLEND_POOL,
    HYPERLEND_POOL_ADDRESS_PROVIDER, HYPE_DECIMALS, KHYPE_BORING_VAULT, USDC_DECIMALS,
};
use url::Url;

#[derive(Debug, Parser)]
#[command(about = "Read KHYPE Boring Vault HyperLend balances and priced NAV.")]
struct Cli {
    /// HyperEVM RPC URL.
    #[arg(long, env = "HYPER_EVM_RPC_URL")]
    rpc_url: String,

    /// HyperLend Pool contract.
    #[arg(long, default_value_t = HYPERLEND_POOL)]
    pool: Address,

    /// Aave/HyperLend data provider used for per-reserve user balances.
    #[arg(long, env = "HYPERLEND_DATA_PROVIDER", default_value_t = HYPERLEND_DATA_PROVIDER)]
    data_provider: Address,

    /// HyperLend pool addresses provider used to discover the reserve price oracle.
    #[arg(long, env = "HYPERLEND_POOL_ADDRESS_PROVIDER", default_value_t = HYPERLEND_POOL_ADDRESS_PROVIDER)]
    pool_address_provider: Address,

    /// Vault address used as onBehalfOf / recipient in generated calldata.
    #[arg(long, default_value_t = KHYPE_BORING_VAULT)]
    boring_vault: Address,

    /// Asset to use for the calldata sketch. Defaults to the first reserve returned by the pool.
    #[arg(long)]
    asset: Option<Address>,

    /// Human amount to encode for the selected asset.
    #[arg(long, default_value = "1")]
    amount: String,

    /// User/vault to query. Defaults to the KHYPE Boring Vault.
    #[arg(long, default_value_t = KHYPE_BORING_VAULT)]
    user: Address,

    /// Optional override for the price of one HYPE in USDC. Defaults to the HyperLend WHYPE/USDC oracle ratio.
    #[arg(long, env = "HYPE_USDC_PRICE")]
    hype_usdc: Option<String>,

    /// Override token price as HYPE per one whole token, e.g. USDC=0.025 or 0xabc...=0.92.
    #[arg(
        long = "asset-hype-price",
        value_name = "ASSET_OR_SYMBOL=HYPE_PER_TOKEN"
    )]
    asset_hype_prices: Vec<String>,

    /// Also print the calldata sketches used for manager Merkle leaves.
    #[arg(long)]
    show_call_sketches: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();
    let cli = Cli::parse();
    let hype_usdc_price = cli
        .hype_usdc
        .as_deref()
        .map(parse_hype_usdc_price)
        .transpose()
        .context("invalid --hype-usdc / HYPE_USDC_PRICE")?;
    let price_overrides = cli
        .asset_hype_prices
        .iter()
        .map(|override_| parse_price_override(override_))
        .collect::<Result<Vec<_>>>()
        .context("invalid --asset-hype-price")?;

    let report = load_hyperlend_report(HyperlendConfig {
        rpc_url: Url::parse(&cli.rpc_url).context("invalid HYPER_EVM_RPC_URL")?,
        pool: cli.pool,
        data_provider: Some(cli.data_provider),
        pool_address_provider: Some(cli.pool_address_provider),
        boring_vault: cli.boring_vault,
        asset: cli.asset,
        amount: cli.amount,
        user: Some(cli.user),
        hype_usdc_price,
        price_overrides,
    })
    .await?;

    println!("HyperLend balances for KHYPE Boring Vault");
    println!("pool: {}", report.pool);
    println!("dataProvider: {}", cli.data_provider);
    println!("poolAddressProvider: {}", cli.pool_address_provider);
    println!("user: {}", cli.user);
    println!("reserves: {}", report.reserves.len());
    if let Some(price) = report.effective_hype_usdc_price {
        println!("hypeUsdcPrice: {}", format_units(price, USDC_DECIMALS));
    }

    if let Some(account) = &report.account_data {
        println!();
        println!("Protocol account data for {}:", account.user);
        println!("  totalCollateralBase: {}", account.total_collateral_base);
        println!("  totalDebtBase: {}", account.total_debt_base);
        println!("  availableBorrowsBase: {}", account.available_borrows_base);
        println!(
            "  currentLiquidationThreshold: {}",
            account.current_liquidation_threshold
        );
        println!("  ltv: {}", account.ltv);
        println!("  healthFactor: {}", account.health_factor);
    }

    println!();
    println!("Per-reserve HyperLend balances");
    println!(
        "{:<18} {:<24} {:<24} {:<24} {:<18} {:<18} collateral",
        "symbol", "supplied", "debt", "net", "hypePrice", "netHype"
    );
    for position in &report.positions {
        let debt = position.total_debt();
        let net = hyperlend_rust_example::SignedAmount::from_difference(position.supplied, debt);
        let hype_price = position
            .hype_price
            .map(|price| format_units(price, HYPE_DECIMALS))
            .unwrap_or_else(|| "unpriced".to_string());
        let net_hype = position
            .net_hype
            .as_ref()
            .map(|value| format_signed_units(value, HYPE_DECIMALS))
            .unwrap_or_else(|| "unpriced".to_string());

        println!(
            "{:<18} {:<24} {:<24} {:<24} {:<18} {:<18} {}",
            position.symbol,
            format_units(position.supplied, position.decimals),
            format_units(debt, position.decimals),
            format_signed_units(&net, position.decimals),
            hype_price,
            net_hype,
            position.usage_as_collateral_enabled
        );
    }

    if let Some(nav) = &report.nav {
        println!();
        println!("Priced HyperLend NAV");
        println!(
            "  suppliedHype: {}",
            format_units(nav.supplied_hype, HYPE_DECIMALS)
        );
        println!("  debtHype: {}", format_units(nav.debt_hype, HYPE_DECIMALS));
        println!(
            "  netHype: {}",
            format_signed_units(&nav.net_hype, HYPE_DECIMALS)
        );
        if let (Some(supplied), Some(debt), Some(net)) =
            (nav.supplied_usdc, nav.debt_usdc, nav.net_usdc.as_ref())
        {
            println!("  suppliedUsdc: {}", format_units(supplied, USDC_DECIMALS));
            println!("  debtUsdc: {}", format_units(debt, USDC_DECIMALS));
            println!("  netUsdc: {}", format_signed_units(net, USDC_DECIMALS));
        } else {
            println!("  netUsdc: unavailable; pass --hype-usdc or HYPE_USDC_PRICE");
        }

        if !nav.unpriced_positions.is_empty() {
            println!();
            println!("Unpriced nonzero balances excluded from priced NAV:");
            for position in &nav.unpriced_positions {
                println!(
                    "  - {} {} supplied={} debt={}",
                    position.symbol, position.asset, position.supplied, position.debt
                );
            }
            println!("  Add --asset-hype-price SYMBOL=VALUE for each unpriced asset.");
        }
    }

    if cli.show_call_sketches {
        println!();
        println!("Calldata sketch for Boring Vault manager leaves");
        println!(
            "asset: {} {}",
            report.selected_symbol, report.selected_asset
        );
        println!(
            "amount: {} raw ({})",
            report.amount,
            format_units(report.amount, report.selected_decimals)
        );
        println!("boringVault: {}", cli.boring_vault);
        println!();

        for call in &report.calls {
            println!("{}", call.signature);
            println!("  target: {}", call.target);
            println!("  valueNonZero: {}", call.can_send_value);
            println!("  selector: 0x{}", hex::encode(call.selector()));
            println!(
                "  sensitiveAddresses: {}",
                format_addresses(&call.sensitive_addresses)
            );
            println!("  calldata: 0x{}", hex::encode(&call.calldata));
        }

        println!();
        println!("Invariant:");
        println!(
            "  leaf = keccak256(abi.encodePacked(decoder, target, value > 0, selector, sensitiveAddresses...))"
        );
        println!(
            "  The Rust calldata above is valid only when the Solidity decoder returns the same sensitive address list."
        );
    }

    Ok(())
}

fn format_addresses(addresses: &[Address]) -> String {
    if addresses.is_empty() {
        return "[]".to_string();
    }

    let joined = addresses
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    format!("[{joined}]")
}
