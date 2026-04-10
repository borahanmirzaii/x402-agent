//! Soroban transaction XDR builder for x402 Stellar payments.
//!
//! Builds a Soroban transaction that:
//! 1. Calls `transfer(from, to, amount)` on a Stellar Asset Contract (SAC)
//! 2. Has the auth entries signed by the client's ed25519 key
//! 3. Has NO envelope signatures (the relayer adds those)
//!
//! ## Soroban Authorization Signing
//!
//! For a Soroban auth entry, the hash to sign is:
//! ```text
//! SHA-256(HashIdPreimageSorobanAuthorization {
//!     network_id: SHA-256(network_passphrase),
//!     nonce: i64,
//!     signature_expiration_ledger: u32,
//!     invocation: SorobanAuthorizedInvocation
//! })
//! ```
//!
//! The ed25519 signature is stored as an ScVal::Map:
//! `{ "public_key": Bytes(pubkey), "signature": Bytes(sig_64) }`

use std::time::{SystemTime, UNIX_EPOCH};
use ed25519_dalek::{SigningKey, Signer};
use sha2::{Sha256, Digest};
use stellar_xdr::curr::{
    AccountId, ContractId, Hash, InvokeContractArgs, InvokeHostFunctionOp, LedgerFootprint,
    MuxedAccount, Operation, OperationBody, Preconditions, PublicKey, ScAddress,
    ScBytes, ScMap, ScMapEntry, ScSymbol, ScVal, SorobanAddressCredentials,
    SorobanAuthorizationEntry, SorobanAuthorizedFunction, SorobanAuthorizedInvocation,
    SorobanCredentials, SorobanResources, SorobanTransactionData, SorobanTransactionDataExt,
    StringM, Transaction, TransactionEnvelope, TransactionExt, TransactionV1Envelope,
    Uint256, VecM, WriteXdr, HashIdPreimage, HashIdPreimageSorobanAuthorization,
    Int128Parts,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use crate::types::PaymentRequirements;

/// Build a Soroban SAC transfer transaction XDR for the x402 Stellar payment flow.
///
/// Returns base64-encoded transaction XDR with signed auth entries and no envelope signatures.
pub fn build_stellar_payment_xdr(
    signing_key: &SigningKey,
    req: &PaymentRequirements,
    network_passphrase: &str,
) -> anyhow::Result<String> {
    let pubkey_bytes = *signing_key.verifying_key().as_bytes();

    // ── Parse addresses ────────────────────────────────────────────────────
    let sac_contract = parse_contract_id(&req.asset)
        .map_err(|_| anyhow::anyhow!("invalid SAC contract address: {}", req.asset))?;

    let pay_to_account = parse_account_id(&req.pay_to)
        .map_err(|_| anyhow::anyhow!("invalid payTo address: {}", req.pay_to))?;

    let from_account = account_id_from_pubkey(pubkey_bytes);

    // ── Parse amount (SAC tokens use 7 decimal places on Stellar) ─────────
    // USDC on Stellar has 7 decimals (e.g., 1_000_000 = 0.1 USDC)
    // The x402 amount field uses the token's native atomic unit
    let amount_i128: i128 = req.amount.parse()
        .map_err(|_| anyhow::anyhow!("invalid amount: {}", req.amount))?;

    // ── Build the contract invocation ──────────────────────────────────────
    let contract_fn = InvokeContractArgs {
        contract_address: ScAddress::Contract(ContractId(sac_contract.clone())),
        function_name: ScSymbol(StringM::try_from("transfer".to_string())?),
        // args is VecM<ScVal> in stellar-xdr 26+
        args: vec![
            ScVal::Address(ScAddress::Account(from_account.clone())),
            ScVal::Address(ScAddress::Account(pay_to_account.clone())),
            ScVal::I128(Int128Parts {
                hi: (amount_i128 >> 64) as i64,
                lo: (amount_i128 & 0xFFFF_FFFF_FFFF_FFFF) as u64,
            }),
        ]
        .try_into()?,
    };

    let root_invocation = SorobanAuthorizedInvocation {
        function: SorobanAuthorizedFunction::ContractFn(contract_fn.clone()),
        sub_invocations: VecM::default(),
    };

    // ── Build nonce and expiry ─────────────────────────────────────────────
    let nonce = generate_auth_nonce();
    // Use a far-future expiry; the facilitator/relayer enforces the actual window.
    let signature_expiration_ledger: u32 = 9_999_999;

    // ── Compute auth hash ─────────────────────────────────────────────────
    let network_id = sha256(network_passphrase.as_bytes());
    let auth_hash = compute_soroban_auth_hash(
        &network_id,
        nonce,
        signature_expiration_ledger,
        &root_invocation,
    )?;

    // ── Sign auth hash with ed25519 ────────────────────────────────────────
    let signature: ed25519_dalek::Signature = signing_key.sign(&auth_hash);
    let sig_bytes = signature.to_bytes(); // 64 bytes

    // ── Build credential ScVal (signature map) ─────────────────────────────
    // Format: Map { "public_key": Bytes(32), "signature": Bytes(64) }
    let sig_map = ScVal::Map(Some(ScMap(
        vec![
            ScMapEntry {
                key: ScVal::Symbol(ScSymbol(StringM::try_from("public_key".to_string())?)),
                val: ScVal::Bytes(ScBytes(pubkey_bytes.to_vec().try_into()?)),
            },
            ScMapEntry {
                key: ScVal::Symbol(ScSymbol(StringM::try_from("signature".to_string())?)),
                val: ScVal::Bytes(ScBytes(sig_bytes.to_vec().try_into()?)),
            },
        ]
        .try_into()?,
    )));

    // ── Build SorobanAuthorizationEntry ───────────────────────────────────
    let auth_entry = SorobanAuthorizationEntry {
        credentials: SorobanCredentials::Address(SorobanAddressCredentials {
            address: ScAddress::Account(from_account),
            nonce,
            signature_expiration_ledger,
            signature: sig_map,
        }),
        root_invocation,
    };

    // ── Build the operation ────────────────────────────────────────────────
    let operation = Operation {
        source_account: None,
        body: OperationBody::InvokeHostFunction(InvokeHostFunctionOp {
            host_function: stellar_xdr::curr::HostFunction::InvokeContract(contract_fn),
            auth: vec![auth_entry].try_into()?,
        }),
    };

    // ── Build minimal Soroban transaction data ────────────────────────────
    let soroban_data = SorobanTransactionData {
        ext: SorobanTransactionDataExt::V0,
        resources: SorobanResources {
            footprint: LedgerFootprint {
                read_only: VecM::default(),
                read_write: VecM::default(),
            },
            instructions: 0,
            disk_read_bytes: 0,  // renamed from read_bytes in stellar-xdr 26
            write_bytes: 0,
        },
        resource_fee: 0,
    };

    // ── Build transaction (unsigned envelope) ─────────────────────────────
    let source_account = MuxedAccount::Ed25519(Uint256(pubkey_bytes));

    let tx = Transaction {
        source_account,
        fee: 0,
        seq_num: stellar_xdr::curr::SequenceNumber(0),
        cond: Preconditions::None, // renamed from time_bounds in stellar-xdr 26
        memo: stellar_xdr::curr::Memo::None,
        operations: vec![operation].try_into()?,
        ext: TransactionExt::V1(soroban_data),
    };

    let envelope = TransactionEnvelope::Tx(TransactionV1Envelope {
        tx,
        signatures: VecM::default(),
    });

    // ── XDR encode and base64 ─────────────────────────────────────────────
    let xdr_bytes = envelope.to_xdr(stellar_xdr::curr::Limits::none())?;
    Ok(STANDARD.encode(&xdr_bytes))
}

/// Compute the Soroban auth preimage hash:
/// SHA-256(HashIdPreimageSorobanAuthorization { network_id, nonce, expiry, invocation })
fn compute_soroban_auth_hash(
    network_id: &[u8; 32],
    nonce: i64,
    signature_expiration_ledger: u32,
    root_invocation: &SorobanAuthorizedInvocation,
) -> anyhow::Result<Vec<u8>> {
    let preimage = HashIdPreimage::SorobanAuthorization(HashIdPreimageSorobanAuthorization {
        network_id: Hash(*network_id),
        nonce,
        signature_expiration_ledger,
        invocation: root_invocation.clone(),
    });

    let preimage_xdr = preimage.to_xdr(stellar_xdr::curr::Limits::none())?;
    Ok(sha256(&preimage_xdr).to_vec())
}

/// SHA-256 helper.
fn sha256(data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize().into()
}

/// Generate a random 64-bit auth nonce (i64 required by Stellar).
fn generate_auth_nonce() -> i64 {
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as i64;
    t ^ (rand::random::<i64>())
}

/// Parse a Stellar contract ID (C...) from strkey to a `Hash`-wrapped `ContractId`.
fn parse_contract_id(s: &str) -> anyhow::Result<Hash> {
    // Contract ID strkey: version byte 0x48 ('C'), 32 bytes, 2-byte checksum
    let decoded = crate::stellar::base32_decode_stellar_public(s)?;
    if decoded.len() != 35 {
        anyhow::bail!("expected 35 bytes for contract address");
    }
    let mut hash = [0u8; 32];
    hash.copy_from_slice(&decoded[1..33]);
    Ok(Hash(hash))
}

/// Parse a Stellar account ID (G...) from strkey to AccountId.
fn parse_account_id(s: &str) -> anyhow::Result<AccountId> {
    use crate::stellar::decode_stellar_account_id;
    let pubkey_bytes = decode_stellar_account_id(s)?;
    Ok(AccountId(PublicKey::PublicKeyTypeEd25519(Uint256(pubkey_bytes))))
}

/// Build AccountId from raw ed25519 public key bytes.
fn account_id_from_pubkey(pubkey: [u8; 32]) -> AccountId {
    AccountId(PublicKey::PublicKeyTypeEd25519(Uint256(pubkey)))
}
