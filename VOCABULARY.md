# Boring Vault Vocabulary

This repo has a compact set of terms that show up in contracts, Merkle root scripts, integration tests, and examples. This document defines them in the way they are used here.

## Architecture Terms

### Boring Vault

The ERC20 share token and asset-holding contract. It intentionally has a small surface: authorized roles can mint/burn shares through `enter`/`exit`, and authorized managers can make arbitrary external calls through `manage`.

In integration work, the vault is usually the account that owns assets, receives position tokens, borrows, repays, claims rewards, and approves protocol contracts.

### Manager

The contract that controls what the vault is allowed to do. In the Arctic architecture this is usually `ManagerWithMerkleVerification`.

The manager does not decide strategy quality. It enforces that each low-level vault call has been pre-authorized by a Merkle leaf.

### Teller

The user deposit/withdrawal entrypoint. Tellers mint or burn vault shares by calling the vault, usually after consulting an accountant for pricing and checking operational restrictions.

### Accountant

The pricing and fee component used by tellers. It supplies exchange-rate information and can pause when rate updates violate configured bounds.

### Strategist

An address authorized to call the manager. Each strategist can have its own Merkle root, which means different strategists can have different allowed action sets.

### Authority / Role

The Solmate `Auth`/`RolesAuthority` permission layer. Roles decide who can call privileged functions such as vault `manage`, manager `setManageRoot`, teller operations, and accountant administration.

## Merkle Authorization Terms

### Manage Leaf

A single allowed action for the vault.

Semi-formally:

```text
leaf = keccak256(abi.encodePacked(
  decoderAndSanitizer,
  target,
  valueNonZero,
  selector,
  packedSensitiveAddresses
))
```

If a runtime call reconstructs this same leaf and provides a valid proof against the strategist's root, the manager can forward the call to the vault.

### Merkle Root

The root hash for a set of manage leaves. In this repo, root creation scripts under `script/MerkleRootCreation/` generate JSON files under `leafs/`.

### Merkle Proof

The sibling hashes needed to prove that one manage leaf belongs to a strategist's Merkle root.

### Target

The contract address the vault will call. Examples include ERC20 token contracts, Aave/HyperLend pools, bridge contracts, staking contracts, routers, and reward distributors.

### Selector

The first 4 bytes of the target function signature. For example:

```text
supply(address,uint256,address,uint16) -> 0x617ba037
```

The selector is part of the manage leaf, so a leaf for one function does not authorize a different function on the same target.

### `valueNonZero`

The boolean in a manage leaf that says whether the vault call may send native ETH/HYPE/etc.

The leaf binds only `value > 0`, not the exact amount. This keeps leaves reusable while still separating payable and non-payable action classes.

### Sensitive Address

An address argument that affects custody, permissions, routing, recipients, refund paths, executors, claimed assets, or position ownership.

Examples:

- ERC20 `approve(spender, amount)` binds `spender`
- HyperLend `supply(asset, amount, onBehalfOf, referralCode)` binds `(asset, onBehalfOf)`
- HyperLend `withdraw(asset, amount, to)` binds `(asset, to)`
- `setUserEMode(uint8)` binds no addresses

### Packed Sensitive Addresses

The `abi.encodePacked(...)` concatenation of all sensitive addresses returned by a decoder for a given calldata payload. This byte string is included in the Merkle leaf.

### Decoder And Sanitizer

A contract that receives the same calldata intended for the target and returns the packed sensitive addresses.

Despite the name, most decoder functions do not mutate or deeply validate protocol state. Their primary job is to extract the address tuple that must be Merkle-bound. Some protocol decoders also reject dangerous calldata shapes.

### Base Decoder

`BaseDecoderAndSanitizer`, which includes common ERC20/vault helper decoders and a fallback that reverts with a known error for unsupported selectors. Merkle root generation can use that fallback to catch missing decoder functions.

### Raw Data Decoder And Sanitizer

The deployed decoder address used by a vault or strategist leaf set. Integration tests often store it in `rawDataDecoderAndSanitizer` even when the concrete contract is protocol-specific.

## Testing And Integration Terms

### Integration Test

A Foundry fork test under `test/integrations/` that builds leaves, creates proofs, sets a manager root, and tries realistic protocol calldata against forked chain state.

These tests prove the protocol call can pass through the Boring Vault authorization path.

### Leaf Helper

A function in `test/resources/MerkleTreeHelper/MerkleTreeHelper.sol` that appends protocol-specific leaves to a `ManageLeaf[]`.

For new protocol work, the helper should mirror the decoder's sensitive-address extraction.

### Sketch

A non-submitted representation of a manager call used for reasoning, testing, and documentation.

In the Rust HyperLend example, a "call sketch" contains:

- function signature
- target
- `valueNonZero`
- selector
- sensitive addresses
- encoded calldata

A sketch is not a Merkle proof and is not a transaction. It is a compact artifact for checking that Rust-generated calldata, Solidity decoder output, and Merkle leaf construction all describe the same action.

### Fork Harness

A local test environment that starts Anvil forked from a live chain. In this repo's Rust HyperLend example, the fork harness follows the Likwid style: use Testcontainers to start Anvil, point the same code path at the local fork endpoint, then assert integration invariants.

### Ignored Test

A Rust test marked `#[ignore]` because it requires external services such as Docker and an RPC URL. Run it explicitly with:

```bash
cargo test -- --ignored
```

### Smoke Test

A high-signal test that exercises the real integration path with minimal assertions. For protocol integrations, a good smoke test proves that expected calls can be authorized and that expected bad call shapes fail at the right boundary.

## HyperLend Terms

### HyperEVM

The Hyperliquid EVM chain. In this repo it is keyed as `hyperEVM`, and its RPC variable is `HYPER_EVM_RPC_URL`.

### HyperLend

An Aave-v3-shaped lending protocol on HyperEVM. This repo models its lending actions through the Aave V3 decoder and adds a HyperLend-specific rewards claim decoder.

### AToken Balance

The interest-bearing supplied balance that HyperLend reports for a user and reserve. In the Rust example this is read from `getUserReserveData(asset, user).currentATokenBalance` and counted as positive HyperLend exposure.

### Variable Debt

The borrow balance that changes with HyperLend's variable borrow rate. In the Rust example this is read from `getUserReserveData(asset, user).currentVariableDebt` and counted as negative HyperLend exposure.

### Stable Debt

The borrow balance tracked under the stable-rate mode. The KHYPE strategy normally uses variable borrow mode, but the NAV reader still subtracts stable debt because HyperLend's user reserve data exposes it and the invariant is debt-mode independent.

### HyperLend NAV

The net value of only the vault's HyperLend position, not the whole Boring Vault. Semi-formally:

```text
HyperLend_NAV_HYPE =
  sum(supplied(asset) * asset_HYPE_price)
- sum((stableDebt(asset) + variableDebt(asset)) * asset_HYPE_price)
```

The Rust example prices HyperLend balances from HyperLend's reserve oracle by default:

```text
HYPE_per_token(asset) = oracle_price(asset) / oracle_price(WHYPE)
```

Manual `--asset-hype-price` values override the oracle, and `HYPE_USDC_PRICE` overrides only the final HYPE-to-USDC display conversion.

### Rewards Distributor

The HyperLend contract that accepts `claim((address,uint256,bytes32[])[])`. The current decoder intentionally returns no sensitive addresses for this call because HyperLend's Merkle proof bounds claimability and rewards transfer to `msg.sender`, which is the vault during manager execution.

## Invariant Terms

### Invariant

A property that must always hold, regardless of scenario. Example:

```text
For all managed calls c:
  execute(c) -> validMerkleProof(c) AND totalSupplyBefore == totalSupplyAfter
```

### Conservation

An invariant category where a quantity must not be created or destroyed unexpectedly. In manager execution, vault share supply is conserved: strategy calls may move assets, but they must not mint or burn vault shares.

### Exclusivity

An invariant category where only one actor or path may perform an operation. In this repo, authorization roots and roles are the main exclusivity mechanisms.
