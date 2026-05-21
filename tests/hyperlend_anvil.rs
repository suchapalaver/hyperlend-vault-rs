use alloy_primitives::Address;
use anyhow::{Context, Result};
use hyperlend_rust_example::{
    load_hyperlend_report, parse_hype_usdc_price, HyperlendConfig, HYPERLEND_DATA_PROVIDER,
    HYPERLEND_POOL, HYPERLEND_POOL_ADDRESS_PROVIDER, KHYPE_BORING_VAULT,
};
use testcontainers_modules::{
    anvil::{AnvilNode, ANVIL_PORT},
    testcontainers::runners::AsyncRunner,
};
use url::Url;

const HYPEREVM_CHAIN_ID: u64 = 999;

#[tokio::test]
#[ignore = "requires Docker and HYPER_EVM_RPC_URL; run with `cargo test -- --ignored`"]
async fn forked_hyperevm_reads_hyperlend_balances_and_call_sketches() -> Result<()> {
    dotenvy::dotenv().ok();
    let fork_url = std::env::var("HYPER_EVM_RPC_URL").context("HYPER_EVM_RPC_URL must be set")?;

    let mut anvil = AnvilNode::latest()
        .with_fork_url(fork_url)
        .with_chain_id(HYPEREVM_CHAIN_ID);
    if let Ok(block) = std::env::var("HYPERLEND_FORK_BLOCK") {
        anvil =
            anvil.with_fork_block_number(block.parse().context("invalid HYPERLEND_FORK_BLOCK")?);
    }

    let node = anvil.start().await?;
    let port = node.get_host_port_ipv4(ANVIL_PORT).await?;
    let rpc_url: Url = format!("http://localhost:{port}")
        .parse()
        .expect("localhost URL is well-formed");

    let report = load_hyperlend_report(HyperlendConfig {
        rpc_url,
        pool: HYPERLEND_POOL,
        data_provider: std::env::var("HYPERLEND_DATA_PROVIDER")
            .ok()
            .map(|value| value.parse::<Address>())
            .transpose()
            .context("invalid HYPERLEND_DATA_PROVIDER")?
            .or(Some(HYPERLEND_DATA_PROVIDER)),
        pool_address_provider: Some(HYPERLEND_POOL_ADDRESS_PROVIDER),
        boring_vault: KHYPE_BORING_VAULT,
        asset: None,
        amount: "1".to_string(),
        user: Some(KHYPE_BORING_VAULT),
        hype_usdc_price: Some(parse_hype_usdc_price("40")?),
        price_overrides: vec![],
    })
    .await?;

    assert!(
        !report.reserves.is_empty(),
        "fork should expose HyperLend reserves"
    );
    assert!(
        report
            .reserves
            .iter()
            .any(|reserve| reserve.asset == report.selected_asset),
        "selected asset should come from getReservesList"
    );
    assert!(
        report.account_data.is_some(),
        "fork should support getUserAccountData for the Boring Vault"
    );
    assert_eq!(
        report.positions.len(),
        report.reserves.len(),
        "fork should read one user reserve balance per HyperLend reserve"
    );
    assert!(report.nav.is_some(), "fork should build a HyperLend NAV");

    assert_call_addresses(
        &report,
        "approve(address,uint256)",
        report.selected_asset,
        &[HYPERLEND_POOL],
    );
    for signature in [
        "supply(address,uint256,address,uint16)",
        "borrow(address,uint256,uint256,uint16,address)",
        "repay(address,uint256,uint256,address)",
        "withdraw(address,uint256,address)",
    ] {
        assert_call_addresses(
            &report,
            signature,
            HYPERLEND_POOL,
            &[report.selected_asset, KHYPE_BORING_VAULT],
        );
    }
    assert_call_addresses(
        &report,
        "setUserUseReserveAsCollateral(address,bool)",
        HYPERLEND_POOL,
        &[report.selected_asset],
    );
    assert_call_addresses(&report, "setUserEMode(uint8)", HYPERLEND_POOL, &[]);
    assert_call_addresses(
        &report,
        "claim((address,uint256,bytes32[])[])",
        hyperlend_rust_example::HYPERLEND_REWARDS_DISTRIBUTOR,
        &[],
    );

    Ok(())
}

fn assert_call_addresses(
    report: &hyperlend_rust_example::HyperlendReport,
    signature: &str,
    target: Address,
    sensitive_addresses: &[Address],
) {
    let call = report
        .calls
        .iter()
        .find(|call| call.signature == signature)
        .unwrap_or_else(|| panic!("missing call sketch for {signature}"));

    assert_eq!(call.target, target, "target mismatch for {signature}");
    assert_eq!(
        call.sensitive_addresses, sensitive_addresses,
        "sensitive address tuple mismatch for {signature}"
    );
    assert_eq!(call.selector().len(), 4, "selector must be 4 bytes");
}
