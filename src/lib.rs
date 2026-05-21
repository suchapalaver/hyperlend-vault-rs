use std::str::FromStr;

use alloy_primitives::{address, Address, U256};
use alloy_provider::ProviderBuilder;
use alloy_rpc_client::RpcClient;
use alloy_sol_types::{sol, SolCall};
use alloy_transport_http::Http;
use anyhow::{anyhow, bail, Context, Result};
use url::Url;

pub const HYPERLEND_POOL: Address = address!("00A89d7a5A02160f20150EbEA7a2b5E4879A1A8b");
pub const HYPERLEND_DATA_PROVIDER: Address = address!("5481bf8d3946E6A3168640c1D7523eB59F055a29");
pub const HYPERLEND_POOL_ADDRESS_PROVIDER: Address =
    address!("72c98246a98bFe64022a3190e7710E157497170C");
pub const HYPERLEND_REWARDS_DISTRIBUTOR: Address =
    address!("889b9DBF1546e1DFD93BC4cacf47eEca7E5B8940");
pub const KHYPE_BORING_VAULT: Address = address!("9BA2EDc44E0A4632EB4723E81d4142353e1bB160");
pub const WHYPE: Address = address!("5555555555555555555555555555555555555555");
pub const KHYPE: Address = address!("fD739d4e423301CE9385c1fb8850539D657C296D");
pub const USDC: Address = address!("b88339CB7199b77E23DB6E890353E22632Ba630f");
pub const USDT: Address = address!("B8CE59FC3717ada4C02eaDF9682A9e934F625ebb");
pub const HYPE_DECIMALS: u8 = 18;
pub const USDC_DECIMALS: u8 = 6;

sol! {
    #[sol(rpc)]
    interface IPool {
        function ADDRESSES_PROVIDER() external view returns (address);
        function getReservesList() external view returns (address[] memory);
        function getUserAccountData(address user) external view returns (
            uint256 totalCollateralBase,
            uint256 totalDebtBase,
            uint256 availableBorrowsBase,
            uint256 currentLiquidationThreshold,
            uint256 ltv,
            uint256 healthFactor
        );

        function supply(address asset, uint256 amount, address onBehalfOf, uint16 referralCode) external;
        function withdraw(address asset, uint256 amount, address to) external returns (uint256);
        function borrow(address asset, uint256 amount, uint256 interestRateMode, uint16 referralCode, address onBehalfOf) external;
        function repay(address asset, uint256 amount, uint256 interestRateMode, address onBehalfOf) external returns (uint256);
        function setUserUseReserveAsCollateral(address asset, bool useAsCollateral) external;
        function setUserEMode(uint8 categoryId) external;
    }

    #[sol(rpc)]
    interface IPoolAddressesProvider {
        function getPriceOracle() external view returns (address);
    }

    #[sol(rpc)]
    interface IPriceOracleGetter {
        function getAssetPrice(address asset) external view returns (uint256);
    }

    #[sol(rpc)]
    interface IERC20Metadata {
        function symbol() external view returns (string memory);
        function decimals() external view returns (uint8);
        function approve(address spender, uint256 amount) external returns (bool);
    }

    #[sol(rpc)]
    interface IAaveProtocolDataProvider {
        struct TokenData {
            string symbol;
            address tokenAddress;
        }

        function getAllReservesTokens() external view returns (TokenData[] memory);
        function getReserveConfigurationData(address asset) external view returns (
            uint256 decimals,
            uint256 ltv,
            uint256 liquidationThreshold,
            uint256 liquidationBonus,
            uint256 reserveFactor,
            bool usageAsCollateralEnabled,
            bool borrowingEnabled,
            bool stableBorrowRateEnabled,
            bool isActive,
            bool isFrozen
        );
        function getReserveData(address asset) external view returns (
            uint256 unbacked,
            uint256 accruedToTreasuryScaled,
            uint256 totalAToken,
            uint256 totalStableDebt,
            uint256 totalVariableDebt,
            uint256 liquidityRate,
            uint256 variableBorrowRate,
            uint256 stableBorrowRate,
            uint256 averageStableBorrowRate,
            uint256 liquidityIndex,
            uint256 variableBorrowIndex,
            uint40 lastUpdateTimestamp
        );
        function getUserReserveData(address asset, address user) external view returns (
            uint256 currentATokenBalance,
            uint256 currentStableDebt,
            uint256 currentVariableDebt,
            uint256 principalStableDebt,
            uint256 scaledVariableDebt,
            uint256 stableBorrowRate,
            uint256 liquidityRate,
            uint40 stableRateLastUpdated,
            bool usageAsCollateralEnabled
        );
    }

    struct Claim {
        address token;
        uint256 amount;
        bytes32[] proof;
    }

    #[sol(rpc)]
    interface IHyperLendRewardsDistributor {
        function claim(Claim[] calldata claims) external;
    }
}

#[derive(Debug, Clone)]
pub struct HyperlendConfig {
    pub rpc_url: Url,
    pub pool: Address,
    pub data_provider: Option<Address>,
    pub pool_address_provider: Option<Address>,
    pub boring_vault: Address,
    pub asset: Option<Address>,
    pub amount: String,
    pub user: Option<Address>,
    pub hype_usdc_price: Option<U256>,
    pub price_overrides: Vec<PriceOverride>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceOverride {
    pub asset_or_symbol: String,
    pub hype_per_token: U256,
}

#[derive(Debug, Clone)]
pub struct ReserveMetadata {
    pub asset: Address,
    pub symbol: String,
    pub decimals: u8,
}

#[derive(Debug, Clone)]
pub struct ReserveConfig {
    pub asset: Address,
    pub symbol: String,
    pub is_active: bool,
    pub is_frozen: bool,
    pub usage_as_collateral_enabled: bool,
    pub borrowing_enabled: bool,
    pub ltv: U256,
    pub liquidation_threshold: U256,
    pub available_liquidity: U256,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReserveOraclePrice {
    pub asset: Address,
    pub symbol: String,
    pub price_in_market_reference_currency: U256,
    pub hype_per_token: Option<U256>,
}

#[derive(Debug, Clone)]
pub struct AccountData {
    pub user: Address,
    pub total_collateral_base: U256,
    pub total_debt_base: U256,
    pub available_borrows_base: U256,
    pub current_liquidation_threshold: U256,
    pub ltv: U256,
    pub health_factor: U256,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedAmount {
    pub is_negative: bool,
    pub magnitude: U256,
}

impl SignedAmount {
    pub fn from_difference(positive: U256, negative: U256) -> Self {
        if positive >= negative {
            Self {
                is_negative: false,
                magnitude: positive - negative,
            }
        } else {
            Self {
                is_negative: true,
                magnitude: negative - positive,
            }
        }
    }

    pub fn zero() -> Self {
        Self {
            is_negative: false,
            magnitude: U256::ZERO,
        }
    }
}

#[derive(Debug, Clone)]
pub struct HyperlendPositionBalance {
    pub asset: Address,
    pub symbol: String,
    pub decimals: u8,
    pub supplied: U256,
    pub stable_debt: U256,
    pub variable_debt: U256,
    pub usage_as_collateral_enabled: bool,
    pub hype_price: Option<U256>,
    pub supplied_hype: Option<U256>,
    pub debt_hype: Option<U256>,
    pub net_hype: Option<SignedAmount>,
}

impl HyperlendPositionBalance {
    pub fn total_debt(&self) -> U256 {
        self.stable_debt.saturating_add(self.variable_debt)
    }

    pub fn has_exposure(&self) -> bool {
        !self.supplied.is_zero() || !self.total_debt().is_zero()
    }
}

#[derive(Debug, Clone)]
pub struct HyperlendUnpricedPosition {
    pub asset: Address,
    pub symbol: String,
    pub supplied: U256,
    pub debt: U256,
}

#[derive(Debug, Clone)]
pub struct HyperlendNav {
    pub user: Address,
    pub supplied_hype: U256,
    pub debt_hype: U256,
    pub net_hype: SignedAmount,
    pub supplied_usdc: Option<U256>,
    pub debt_usdc: Option<U256>,
    pub net_usdc: Option<SignedAmount>,
    pub unpriced_positions: Vec<HyperlendUnpricedPosition>,
}

#[derive(Debug, Clone)]
pub struct ManagerCallSketch {
    pub signature: &'static str,
    pub target: Address,
    pub can_send_value: bool,
    pub sensitive_addresses: Vec<Address>,
    pub calldata: Vec<u8>,
}

impl ManagerCallSketch {
    pub fn selector(&self) -> &[u8] {
        &self.calldata[..4]
    }
}

#[derive(Debug, Clone)]
pub struct HyperlendReport {
    pub pool: Address,
    pub reserves: Vec<ReserveMetadata>,
    pub data_provider_reserves: Vec<ReserveMetadata>,
    pub reserve_configs: Vec<ReserveConfig>,
    pub oracle_prices: Vec<ReserveOraclePrice>,
    pub effective_hype_usdc_price: Option<U256>,
    pub account_data: Option<AccountData>,
    pub positions: Vec<HyperlendPositionBalance>,
    pub nav: Option<HyperlendNav>,
    pub selected_asset: Address,
    pub selected_symbol: String,
    pub selected_decimals: u8,
    pub amount: U256,
    pub calls: Vec<ManagerCallSketch>,
}

pub async fn load_hyperlend_report(config: HyperlendConfig) -> Result<HyperlendReport> {
    let http = Http::new(config.rpc_url);
    let rpc = RpcClient::new(http, false);
    let provider = ProviderBuilder::new()
        .disable_recommended_fillers()
        .connect_client(rpc);

    let pool = IPool::new(config.pool, &provider);
    let reserves = pool
        .getReservesList()
        .call()
        .await
        .context("getReservesList failed")?;
    if reserves.is_empty() {
        bail!("pool returned no reserves");
    }

    let mut reserve_metadata = Vec::with_capacity(reserves.len());
    for reserve in &reserves {
        let token = IERC20Metadata::new(*reserve, &provider);
        let symbol = token
            .symbol()
            .call()
            .await
            .unwrap_or_else(|_| "UNKNOWN".to_string());
        let decimals = token.decimals().call().await.unwrap_or(18);
        reserve_metadata.push(ReserveMetadata {
            asset: *reserve,
            symbol,
            decimals,
        });
    }

    let mut data_provider_reserves = Vec::new();
    let mut reserve_configs = Vec::new();
    if let Some(data_provider_address) = config.data_provider {
        let data_provider = IAaveProtocolDataProvider::new(data_provider_address, &provider);
        data_provider_reserves = data_provider
            .getAllReservesTokens()
            .call()
            .await
            .context("getAllReservesTokens failed")?
            .into_iter()
            .map(|token| ReserveMetadata {
                asset: token.tokenAddress,
                symbol: token.symbol,
                decimals: 0,
            })
            .collect();

        for reserve in &reserve_metadata {
            let config = data_provider
                .getReserveConfigurationData(reserve.asset)
                .call()
                .await
                .with_context(|| {
                    format!("getReserveConfigurationData failed for {}", reserve.asset)
                })?;
            let data = data_provider
                .getReserveData(reserve.asset)
                .call()
                .await
                .with_context(|| format!("getReserveData failed for {}", reserve.asset))?;
            let available_liquidity = data
                .totalAToken
                .saturating_sub(data.totalStableDebt)
                .saturating_sub(data.totalVariableDebt);

            reserve_configs.push(ReserveConfig {
                asset: reserve.asset,
                symbol: reserve.symbol.clone(),
                is_active: config.isActive,
                is_frozen: config.isFrozen,
                usage_as_collateral_enabled: config.usageAsCollateralEnabled,
                borrowing_enabled: config.borrowingEnabled,
                ltv: config.ltv,
                liquidation_threshold: config.liquidationThreshold,
                available_liquidity,
            });
        }
    }

    let pool_address_provider = match config.pool_address_provider {
        Some(address) => Some(address),
        None => Some(
            pool.ADDRESSES_PROVIDER()
                .call()
                .await
                .context("ADDRESSES_PROVIDER failed")?,
        ),
    };

    let mut oracle_prices = Vec::new();
    if let Some(pool_address_provider) = pool_address_provider {
        let addresses_provider = IPoolAddressesProvider::new(pool_address_provider, &provider);
        let price_oracle = addresses_provider
            .getPriceOracle()
            .call()
            .await
            .context("getPriceOracle failed")?;
        let price_oracle = IPriceOracleGetter::new(price_oracle, &provider);

        for reserve in &reserve_metadata {
            let price = price_oracle
                .getAssetPrice(reserve.asset)
                .call()
                .await
                .with_context(|| {
                    format!(
                        "getAssetPrice failed for {} {}",
                        reserve.symbol, reserve.asset
                    )
                })?;
            oracle_prices.push(ReserveOraclePrice {
                asset: reserve.asset,
                symbol: reserve.symbol.clone(),
                price_in_market_reference_currency: price,
                hype_per_token: None,
            });
        }

        let whype_oracle_price = oracle_prices
            .iter()
            .find(|reserve| {
                reserve.asset == WHYPE
                    || matches!(normalize_symbol(&reserve.symbol).as_str(), "HYPE" | "WHYPE")
            })
            .map(|reserve| reserve.price_in_market_reference_currency)
            .filter(|price| !price.is_zero());

        for reserve in &mut oracle_prices {
            reserve.hype_per_token = whype_oracle_price.and_then(|whype_price| {
                oracle_price_to_hype(reserve.price_in_market_reference_currency, whype_price)
            });
        }
    }

    let effective_hype_usdc_price = config
        .hype_usdc_price
        .or_else(|| hype_usdc_price_from_oracle(&oracle_prices));

    let account_data = if let Some(user) = config.user {
        let account = pool
            .getUserAccountData(user)
            .call()
            .await
            .context("getUserAccountData failed")?;
        Some(AccountData {
            user,
            total_collateral_base: account.totalCollateralBase,
            total_debt_base: account.totalDebtBase,
            available_borrows_base: account.availableBorrowsBase,
            current_liquidation_threshold: account.currentLiquidationThreshold,
            ltv: account.ltv,
            health_factor: account.healthFactor,
        })
    } else {
        None
    };

    let mut positions = Vec::new();
    if let (Some(user), Some(data_provider_address)) = (config.user, config.data_provider) {
        let data_provider = IAaveProtocolDataProvider::new(data_provider_address, &provider);
        for reserve in &reserve_metadata {
            let balance = data_provider
                .getUserReserveData(reserve.asset, user)
                .call()
                .await
                .with_context(|| {
                    format!(
                        "getUserReserveData failed for {} {}",
                        reserve.symbol, reserve.asset
                    )
                })?;
            let debt = balance
                .currentStableDebt
                .checked_add(balance.currentVariableDebt)
                .ok_or_else(|| anyhow!("debt overflow for {}", reserve.asset))?;
            let hype_price = hype_price_for_asset(
                reserve.asset,
                &reserve.symbol,
                &config.price_overrides,
                &oracle_prices,
                effective_hype_usdc_price,
            );
            let supplied_hype = hype_price.and_then(|price| {
                value_to_hype(balance.currentATokenBalance, reserve.decimals, price)
            });
            let debt_hype =
                hype_price.and_then(|price| value_to_hype(debt, reserve.decimals, price));
            let net_hype = supplied_hype
                .zip(debt_hype)
                .map(|(supplied, debt)| SignedAmount::from_difference(supplied, debt));

            positions.push(HyperlendPositionBalance {
                asset: reserve.asset,
                symbol: reserve.symbol.clone(),
                decimals: reserve.decimals,
                supplied: balance.currentATokenBalance,
                stable_debt: balance.currentStableDebt,
                variable_debt: balance.currentVariableDebt,
                usage_as_collateral_enabled: balance.usageAsCollateralEnabled,
                hype_price,
                supplied_hype,
                debt_hype,
                net_hype,
            });
        }
    }

    let nav = config
        .user
        .map(|user| calculate_hyperlend_nav(user, &positions, effective_hype_usdc_price));

    let selected_asset = config.asset.unwrap_or(reserve_metadata[0].asset);
    let selected = reserve_metadata
        .iter()
        .find(|reserve| reserve.asset == selected_asset)
        .cloned()
        .unwrap_or(ReserveMetadata {
            asset: selected_asset,
            symbol: "UNKNOWN".to_string(),
            decimals: 18,
        });
    let amount = parse_units(&config.amount, selected.decimals).with_context(|| {
        format!(
            "invalid amount {} for {} decimals",
            config.amount, selected.decimals
        )
    })?;
    let calls =
        build_manager_call_sketches(config.pool, selected_asset, amount, config.boring_vault);

    Ok(HyperlendReport {
        pool: config.pool,
        reserves: reserve_metadata,
        data_provider_reserves,
        reserve_configs,
        oracle_prices,
        effective_hype_usdc_price,
        account_data,
        positions,
        nav,
        selected_asset,
        selected_symbol: selected.symbol,
        selected_decimals: selected.decimals,
        amount,
        calls,
    })
}

pub fn build_manager_call_sketches(
    pool: Address,
    asset: Address,
    amount: U256,
    boring_vault: Address,
) -> Vec<ManagerCallSketch> {
    vec![
        ManagerCallSketch {
            signature: "approve(address,uint256)",
            target: asset,
            can_send_value: false,
            sensitive_addresses: vec![pool],
            calldata: IERC20Metadata::approveCall {
                spender: pool,
                amount: U256::MAX,
            }
            .abi_encode(),
        },
        ManagerCallSketch {
            signature: "supply(address,uint256,address,uint16)",
            target: pool,
            can_send_value: false,
            sensitive_addresses: vec![asset, boring_vault],
            calldata: IPool::supplyCall {
                asset,
                amount,
                onBehalfOf: boring_vault,
                referralCode: 0,
            }
            .abi_encode(),
        },
        ManagerCallSketch {
            signature: "borrow(address,uint256,uint256,uint16,address)",
            target: pool,
            can_send_value: false,
            sensitive_addresses: vec![asset, boring_vault],
            calldata: IPool::borrowCall {
                asset,
                amount,
                interestRateMode: U256::from(2),
                referralCode: 0,
                onBehalfOf: boring_vault,
            }
            .abi_encode(),
        },
        ManagerCallSketch {
            signature: "repay(address,uint256,uint256,address)",
            target: pool,
            can_send_value: false,
            sensitive_addresses: vec![asset, boring_vault],
            calldata: IPool::repayCall {
                asset,
                amount,
                interestRateMode: U256::from(2),
                onBehalfOf: boring_vault,
            }
            .abi_encode(),
        },
        ManagerCallSketch {
            signature: "withdraw(address,uint256,address)",
            target: pool,
            can_send_value: false,
            sensitive_addresses: vec![asset, boring_vault],
            calldata: IPool::withdrawCall {
                asset,
                amount,
                to: boring_vault,
            }
            .abi_encode(),
        },
        ManagerCallSketch {
            signature: "setUserUseReserveAsCollateral(address,bool)",
            target: pool,
            can_send_value: false,
            sensitive_addresses: vec![asset],
            calldata: IPool::setUserUseReserveAsCollateralCall {
                asset,
                useAsCollateral: true,
            }
            .abi_encode(),
        },
        ManagerCallSketch {
            signature: "setUserEMode(uint8)",
            target: pool,
            can_send_value: false,
            sensitive_addresses: vec![],
            calldata: IPool::setUserEModeCall { categoryId: 0 }.abi_encode(),
        },
        ManagerCallSketch {
            signature: "claim((address,uint256,bytes32[])[])",
            target: HYPERLEND_REWARDS_DISTRIBUTOR,
            can_send_value: false,
            sensitive_addresses: vec![],
            calldata: IHyperLendRewardsDistributor::claimCall { claims: vec![] }.abi_encode(),
        },
    ]
}

pub fn parse_price_override(input: &str) -> Result<PriceOverride> {
    let (asset_or_symbol, hype_per_token) = input
        .split_once('=')
        .ok_or_else(|| anyhow!("price override must use ASSET_OR_SYMBOL=HYPE_PER_TOKEN"))?;
    let asset_or_symbol = asset_or_symbol.trim();
    let hype_per_token = hype_per_token.trim();

    if asset_or_symbol.is_empty() {
        bail!("price override asset or symbol cannot be empty");
    }
    if hype_per_token.is_empty() {
        bail!("price override value cannot be empty");
    }

    Ok(PriceOverride {
        asset_or_symbol: asset_or_symbol.to_string(),
        hype_per_token: parse_units(hype_per_token, HYPE_DECIMALS)?,
    })
}

pub fn parse_hype_usdc_price(input: &str) -> Result<U256> {
    let price = parse_units(input, USDC_DECIMALS)?;
    if price.is_zero() {
        bail!("HYPE/USDC price must be greater than zero");
    }
    Ok(price)
}

pub fn calculate_hyperlend_nav(
    user: Address,
    positions: &[HyperlendPositionBalance],
    hype_usdc_price: Option<U256>,
) -> HyperlendNav {
    let mut supplied_hype = U256::ZERO;
    let mut debt_hype = U256::ZERO;
    let mut unpriced_positions = Vec::new();

    for position in positions {
        match (position.supplied_hype, position.debt_hype) {
            (Some(supplied), Some(debt)) => {
                supplied_hype = supplied_hype.saturating_add(supplied);
                debt_hype = debt_hype.saturating_add(debt);
            }
            _ if position.has_exposure() => {
                unpriced_positions.push(HyperlendUnpricedPosition {
                    asset: position.asset,
                    symbol: position.symbol.clone(),
                    supplied: position.supplied,
                    debt: position.total_debt(),
                });
            }
            _ => {}
        }
    }

    let supplied_usdc = hype_usdc_price.and_then(|price| hype_to_usdc(supplied_hype, price));
    let debt_usdc = hype_usdc_price.and_then(|price| hype_to_usdc(debt_hype, price));
    let net_usdc = supplied_usdc
        .zip(debt_usdc)
        .map(|(supplied, debt)| SignedAmount::from_difference(supplied, debt));

    HyperlendNav {
        user,
        supplied_hype,
        debt_hype,
        net_hype: SignedAmount::from_difference(supplied_hype, debt_hype),
        supplied_usdc,
        debt_usdc,
        net_usdc,
        unpriced_positions,
    }
}

pub fn hype_price_for_asset(
    asset: Address,
    symbol: &str,
    price_overrides: &[PriceOverride],
    oracle_prices: &[ReserveOraclePrice],
    fallback_hype_usdc_price: Option<U256>,
) -> Option<U256> {
    for override_ in price_overrides {
        if override_.asset_or_symbol.eq_ignore_ascii_case(symbol) {
            return Some(override_.hype_per_token);
        }
        if let Ok(override_asset) = Address::from_str(&override_.asset_or_symbol) {
            if override_asset == asset {
                return Some(override_.hype_per_token);
            }
        }
    }

    if let Some(oracle_price) = reserve_oracle_price_for_asset(asset, symbol, oracle_prices) {
        if let Some(hype_per_token) = oracle_price.hype_per_token {
            return Some(hype_per_token);
        }
    }

    let normalized_symbol = normalize_symbol(symbol);
    if asset == WHYPE || matches!(normalized_symbol.as_str(), "HYPE" | "WHYPE") {
        return Some(pow10(HYPE_DECIMALS));
    }

    if asset == USDC || asset == USDT || matches!(normalized_symbol.as_str(), "USDC" | "USDT") {
        return fallback_hype_usdc_price.and_then(|price| {
            pow10(HYPE_DECIMALS)
                .checked_mul(pow10(USDC_DECIMALS))
                .map(|scaled| scaled / price)
        });
    }

    None
}

pub fn reserve_oracle_price_for_asset<'a>(
    asset: Address,
    symbol: &str,
    oracle_prices: &'a [ReserveOraclePrice],
) -> Option<&'a ReserveOraclePrice> {
    let normalized_symbol = normalize_symbol(symbol);
    oracle_prices
        .iter()
        .find(|price| price.asset == asset || normalize_symbol(&price.symbol) == normalized_symbol)
}

pub fn oracle_price_to_hype(asset_price: U256, whype_price: U256) -> Option<U256> {
    if asset_price.is_zero() || whype_price.is_zero() {
        return None;
    }

    asset_price
        .checked_mul(pow10(HYPE_DECIMALS))
        .map(|scaled| scaled / whype_price)
}

pub fn hype_usdc_price_from_oracle(oracle_prices: &[ReserveOraclePrice]) -> Option<U256> {
    let whype_price = oracle_prices
        .iter()
        .find(|price| {
            price.asset == WHYPE
                || matches!(normalize_symbol(&price.symbol).as_str(), "HYPE" | "WHYPE")
        })?
        .price_in_market_reference_currency;
    let usdc_price = oracle_prices
        .iter()
        .find(|price| price.asset == USDC || normalize_symbol(&price.symbol) == "USDC")?
        .price_in_market_reference_currency;

    if whype_price.is_zero() || usdc_price.is_zero() {
        return None;
    }

    whype_price
        .checked_mul(pow10(USDC_DECIMALS))
        .map(|scaled| scaled / usdc_price)
}

pub fn value_to_hype(amount: U256, decimals: u8, hype_per_token: U256) -> Option<U256> {
    amount
        .checked_mul(hype_per_token)
        .map(|scaled| scaled / pow10(decimals))
}

pub fn hype_to_usdc(hype_amount: U256, hype_usdc_price: U256) -> Option<U256> {
    hype_amount
        .checked_mul(hype_usdc_price)
        .map(|scaled| scaled / pow10(HYPE_DECIMALS))
}

pub fn parse_units(input: &str, decimals: u8) -> Result<U256> {
    let (whole, fractional) = input
        .split_once('.')
        .map_or((input, ""), |(whole, fractional)| (whole, fractional));

    if whole.is_empty() && fractional.is_empty() {
        bail!("empty amount");
    }
    if fractional.len() > decimals as usize {
        bail!("too many fractional digits for token decimals");
    }
    if !whole.chars().all(|c| c.is_ascii_digit()) || !fractional.chars().all(|c| c.is_ascii_digit())
    {
        bail!("amount must contain only decimal digits and at most one dot");
    }

    let whole = if whole.is_empty() {
        U256::ZERO
    } else {
        U256::from_str(whole).context("invalid whole amount")?
    };

    let mut fractional_string = fractional.to_string();
    fractional_string.extend(std::iter::repeat_n(
        '0',
        decimals as usize - fractional.len(),
    ));
    let fractional = if fractional_string.is_empty() {
        U256::ZERO
    } else {
        U256::from_str(&fractional_string).context("invalid fractional amount")?
    };

    whole
        .checked_mul(pow10(decimals))
        .and_then(|scaled| scaled.checked_add(fractional))
        .ok_or_else(|| anyhow!("amount overflow"))
}

pub fn format_units(value: U256, decimals: u8) -> String {
    let scale = pow10(decimals);
    if scale.is_zero() {
        return value.to_string();
    }

    let whole = value / scale;
    let fractional = value % scale;
    if fractional.is_zero() {
        return whole.to_string();
    }

    let width = decimals as usize;
    let mut fractional = fractional.to_string();
    if fractional.len() < width {
        fractional = format!("{}{}", "0".repeat(width - fractional.len()), fractional);
    }
    while fractional.ends_with('0') {
        fractional.pop();
    }

    format!("{whole}.{fractional}")
}

pub fn format_signed_units(value: &SignedAmount, decimals: u8) -> String {
    let formatted = format_units(value.magnitude, decimals);
    if value.is_negative && !value.magnitude.is_zero() {
        format!("-{formatted}")
    } else {
        formatted
    }
}

fn normalize_symbol(symbol: &str) -> String {
    symbol
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_uppercase()
}

fn pow10(decimals: u8) -> U256 {
    let mut value = U256::from(1);
    for _ in 0..decimals {
        value *= U256::from(10);
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_units_rejects_ambiguous_amounts() {
        assert!(parse_units("", 18).is_err());
        assert!(parse_units("1.0000001", 6).is_err());
        assert!(parse_units("1e18", 18).is_err());
        assert!(parse_units("-1", 18).is_err());
    }

    #[test]
    fn parse_units_handles_decimal_edge_cases() {
        assert_eq!(parse_units("1.25", 6).unwrap(), U256::from(1_250_000));
        assert_eq!(parse_units(".5", 8).unwrap(), U256::from(50_000_000));
        assert_eq!(parse_units("5", 0).unwrap(), U256::from(5));
    }

    #[test]
    fn stablecoin_price_from_hype_usdc_values_hype() {
        let hype_usdc_price = parse_hype_usdc_price("20").unwrap();
        let usdc_hype_price = hype_price_for_asset(USDC, "USDC", &[], &[], Some(hype_usdc_price))
            .expect("USDC can be priced from HYPE/USDC");

        assert_eq!(usdc_hype_price, parse_units("0.05", 18).unwrap());
        assert_eq!(
            value_to_hype(parse_units("10", 6).unwrap(), 6, usdc_hype_price),
            Some(parse_units("0.5", 18).unwrap())
        );
    }

    #[test]
    fn oracle_prices_khype_relative_to_whype() {
        let oracle_prices = vec![
            ReserveOraclePrice {
                asset: WHYPE,
                symbol: "WHYPE".to_string(),
                price_in_market_reference_currency: U256::from(50_000_000_000u64),
                hype_per_token: Some(parse_units("1", 18).unwrap()),
            },
            ReserveOraclePrice {
                asset: KHYPE,
                symbol: "kHYPE".to_string(),
                price_in_market_reference_currency: U256::from(51_000_000_000u64),
                hype_per_token: Some(parse_units("1.02", 18).unwrap()),
            },
        ];

        assert_eq!(
            hype_price_for_asset(KHYPE, "kHYPE", &[], &oracle_prices, None),
            Some(parse_units("1.02", 18).unwrap())
        );
        assert_eq!(
            hype_usdc_price_from_oracle(&[
                oracle_prices[0].clone(),
                ReserveOraclePrice {
                    asset: USDC,
                    symbol: "USDC".to_string(),
                    price_in_market_reference_currency: U256::from(1_000_000_000u64),
                    hype_per_token: Some(parse_units("0.02", 18).unwrap()),
                },
            ]),
            Some(parse_units("50", 6).unwrap())
        );
    }

    #[test]
    fn nav_sums_priced_supplies_minus_debts() {
        let positions = vec![
            HyperlendPositionBalance {
                asset: WHYPE,
                symbol: "WHYPE".to_string(),
                decimals: 18,
                supplied: parse_units("3", 18).unwrap(),
                stable_debt: U256::ZERO,
                variable_debt: parse_units("1", 18).unwrap(),
                usage_as_collateral_enabled: true,
                hype_price: Some(parse_units("1", 18).unwrap()),
                supplied_hype: Some(parse_units("3", 18).unwrap()),
                debt_hype: Some(parse_units("1", 18).unwrap()),
                net_hype: Some(SignedAmount::from_difference(
                    parse_units("3", 18).unwrap(),
                    parse_units("1", 18).unwrap(),
                )),
            },
            HyperlendPositionBalance {
                asset: address!("2222222222222222222222222222222222222222"),
                symbol: "UNKNOWN".to_string(),
                decimals: 18,
                supplied: parse_units("4", 18).unwrap(),
                stable_debt: U256::ZERO,
                variable_debt: U256::ZERO,
                usage_as_collateral_enabled: false,
                hype_price: None,
                supplied_hype: None,
                debt_hype: None,
                net_hype: None,
            },
        ];

        let nav = calculate_hyperlend_nav(
            KHYPE_BORING_VAULT,
            &positions,
            Some(parse_hype_usdc_price("40").unwrap()),
        );

        assert_eq!(nav.supplied_hype, parse_units("3", 18).unwrap());
        assert_eq!(nav.debt_hype, parse_units("1", 18).unwrap());
        assert_eq!(
            nav.net_hype,
            SignedAmount::from_difference(
                parse_units("3", 18).unwrap(),
                parse_units("1", 18).unwrap()
            )
        );
        assert_eq!(nav.supplied_usdc, Some(parse_units("120", 6).unwrap()));
        assert_eq!(nav.debt_usdc, Some(parse_units("40", 6).unwrap()));
        assert_eq!(nav.unpriced_positions.len(), 1);
    }

    #[test]
    fn price_override_can_target_symbol_or_address() {
        let by_symbol = parse_price_override("PT-kHYPE=0.91").unwrap();
        let by_address =
            parse_price_override("0x311dB0FDe558689550c68355783c95eFDfe25329=0.88").unwrap();
        let asset = address!("311dB0FDe558689550c68355783c95eFDfe25329");

        assert_eq!(
            hype_price_for_asset(asset, "PT-kHYPE", &[by_symbol], &[], None),
            Some(parse_units("0.91", 18).unwrap())
        );
        assert_eq!(
            hype_price_for_asset(asset, "anything", &[by_address], &[], None),
            Some(parse_units("0.88", 18).unwrap())
        );
    }

    #[test]
    fn manager_call_sketches_bind_decoder_sensitive_addresses() {
        let asset = address!("1111111111111111111111111111111111111111");
        let amount = U256::from(1_000_000);
        let calls = build_manager_call_sketches(HYPERLEND_POOL, asset, amount, KHYPE_BORING_VAULT);

        let supply = calls
            .iter()
            .find(|call| call.signature.starts_with("supply("))
            .expect("supply sketch exists");
        assert_eq!(supply.target, HYPERLEND_POOL);
        assert_eq!(supply.sensitive_addresses, vec![asset, KHYPE_BORING_VAULT]);

        let e_mode = calls
            .iter()
            .find(|call| call.signature == "setUserEMode(uint8)")
            .expect("e-mode sketch exists");
        assert!(e_mode.sensitive_addresses.is_empty());

        let claim = calls
            .iter()
            .find(|call| call.signature.starts_with("claim("))
            .expect("claim sketch exists");
        assert_eq!(claim.target, HYPERLEND_REWARDS_DISTRIBUTOR);
        assert!(claim.sensitive_addresses.is_empty());
    }
}
