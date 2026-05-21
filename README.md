# HyperLend Rust Example

This example reads the KHYPE Boring Vault's HyperLend balances on HyperEVM and calculates the priced HyperLend-only NAV.

It deliberately mirrors the local HyperLend TypeScript SDK's read path, but uses Rust and Alloy:

- read HyperLend reserves from the Pool
- read per-reserve vault balances from the Aave-style data provider
- print supplied balances, stable debt, variable debt, and net exposure
- calculate HYPE-equivalent and USDC-equivalent NAV for the priced balances
- report any nonzero unpriced positions instead of silently including them
- optionally print Boring Vault manager calldata sketches
- run an ignored Testcontainers Anvil fork test, following the style used in Likwid fork examples

## NAV Scope

This is intentionally not the whole Boring Vault NAV. It only answers:

```text
What is the KHYPE vault's net HyperLend position worth?
```

The invariant is:

```text
HyperLend_NAV_HYPE =
  sum(supplied(asset) * asset_HYPE_price)
- sum(debt(asset) * asset_HYPE_price)
```

Per asset:

```text
asset_value_HYPE = raw_balance * HYPE_per_token / 10 ** asset_decimals
asset_value_USDC = asset_value_HYPE * HYPE_USDC_price
```

By default, the CLI gets reserve prices from HyperLend's price oracle and converts every asset into HYPE by dividing its oracle price by the WHYPE oracle price:

```text
HYPE_per_token(asset) =
  priceInMarketReferenceCurrency(asset)
  / priceInMarketReferenceCurrency(WHYPE)
```

This matters for `kHYPE`: it is a yield-bearing/staking receipt, so `1 kHYPE` should not be assumed to equal `1 HYPE` for HyperLend NAV. The vault accountant config may treat `KHYPE` as pegged for deposit/accountant policy, but HyperLend collateral and debt value should use HyperLend's own reserve oracle.

Manual prices from `--asset-hype-price` override the HyperLend oracle. `HYPE_USDC_PRICE` overrides only the final HYPE-to-USDC display price; if omitted, the CLI derives it from HyperLend's WHYPE/USDC oracle ratio.

## Requirements

- Rust toolchain
- `HYPER_EVM_RPC_URL` for live reads and fork tests
- Docker for the ignored Anvil fork test

Optional:

- `HYPERLEND_DATA_PROVIDER` to override the default data provider
- `HYPERLEND_POOL_ADDRESS_PROVIDER` to override the default pool addresses provider
- `HYPE_USDC_PRICE` to override the oracle-derived HYPE-to-USDC display price
- `HYPERLEND_FORK_BLOCK` to pin the Anvil fork block

## Run The CLI

From this directory:

```bash
export HYPER_EVM_RPC_URL="https://..."

cargo run
```

HTTPS RPC URLs are supported. The example enables Alloy's Rustls-backed Reqwest transport because most public HyperEVM endpoints use `https://`.

The default user is the KHYPE Boring Vault:

```text
0x9BA2EDc44E0A4632EB4723E81d4142353e1bB160
```

The default HyperLend data provider is the address used by the local TypeScript SDK example:

```text
0x5481bf8d3946E6A3168640c1D7523eB59F055a29
```

The default pool addresses provider is also taken from the local TypeScript SDK example and is used to discover the HyperLend price oracle:

```text
0x72c98246a98bFe64022a3190e7710E157497170C
```

Price a non-default asset:

```bash
cargo run -- \
  --asset-hype-price PT-kHYPE=0.91 \
  --asset-hype-price 0xea84ca9849D9e76a78B91F221F84e9Ca065FC9f5=0.84
```

Print the optional calldata sketches:

```bash
cargo run -- --show-call-sketches
```

The Rust output calls these entries `sketches`: they are not transactions to submit directly. They are inspection artifacts showing the target, selector, calldata, and sensitive-address tuple that must match the Solidity decoder and Merkle leaf.

## Tests

Fast unit tests cover only the local validation and invariant logic we own:

```bash
cargo test
```

The fork test is ignored by default because it needs Docker and an RPC URL. It starts a Testcontainers Anvil node forked from HyperEVM, runs the same Rust report path against the fork endpoint, and asserts the generated call sketches bind the expected Boring Vault sensitive addresses.

```bash
export HYPER_EVM_RPC_URL="https://..."

cargo test -- --ignored
```

To make the fork deterministic:

```bash
export HYPERLEND_FORK_BLOCK="9637765"
cargo test -- --ignored
```

## What To Verify

When using this example to prepare a HyperLend integration, check:

- the pool returns the expected reserve list
- each reserve produces one per-user balance row
- priced NAV is complete only when there are no nonzero unpriced rows
- `suppliedHype - debtHype = netHype`
- `netUsdc / hypeUsdcPrice = netHype`, ignoring rounding
- `kHYPE` uses the HyperLend oracle ratio `price(kHYPE) / price(WHYPE)`, not a hardcoded 1:1 peg
- `approve` binds only the HyperLend pool spender
- `supply`, `borrow`, `repay`, and `withdraw` bind `(asset, boringVault)`
- `setUserUseReserveAsCollateral` binds only `asset`
- `setUserEMode` binds no addresses
- HyperLend rewards `claim((address,uint256,bytes32[])[])` binds no addresses because the reward proof controls claimability and rewards transfer to `msg.sender`

See [`../../VOCABULARY.md`](../../VOCABULARY.md) for the repo-specific terms used here.
