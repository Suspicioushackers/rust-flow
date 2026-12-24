use hmac::{Hmac, Mac};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

type HmacSha256 = Hmac<Sha256>;

pub fn secret_key_bytes() -> [u8; 32] {
    let raw = std::env::var("RUSTFLOW_SECRET_KEY")
        .unwrap_or_else(|_| "rustflow-local-dev-secret-change-in-production".to_string());
    let mut hasher = Sha256::new();
    hasher.update(raw.as_bytes());
    let result = hasher.finalize();
    let mut key = [0u8; 32];
    key.copy_from_slice(&result[..32]);
    key
}

pub fn hash_password(password: &str) -> String {
    let salt = Uuid::new_v4().simple().to_string();
    let mut hasher = Sha256::new();
    hasher.update(salt.as_bytes());
    hasher.update(b":");
    hasher.update(password.as_bytes());
    let digest = hex::encode(hasher.finalize());
    format!("{salt}${digest}")
}

pub fn verify_password(password: &str, stored: &str) -> bool {
    let Some((salt, expected_hex)) = stored.split_once('$') else {
        return false;
    };
    let mut hasher = Sha256::new();
    hasher.update(salt.as_bytes());
    hasher.update(b":");
    hasher.update(password.as_bytes());
    let actual_hex = hex::encode(hasher.finalize());
    constant_time_eq(actual_hex.as_bytes(), expected_hex.as_bytes())
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Encrypts a JSON object using a SHA-256 CTR keystream + HMAC-SHA256 tag.
pub fn encrypt_secret_json(value: &Value) -> Result<String, String> {
    let plaintext = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    let key = secret_key_bytes();
    let nonce = *Uuid::new_v4().as_bytes();

    let mut ciphertext = Vec::with_capacity(plaintext.len());
    for (idx, chunk) in plaintext.chunks(32).enumerate() {
        let block = keystream_block(&key, &nonce, idx as u32);
        for (i, byte) in chunk.iter().enumerate() {
            ciphertext.push(byte ^ block[i]);
        }
    }

    let mut mac = <HmacSha256 as Mac>::new_from_slice(&key).map_err(|e| e.to_string())?;
    mac.update(&nonce);
    mac.update(&ciphertext);
    let tag = mac.finalize().into_bytes();

    Ok(format!(
        "v1:{}:{}:{}",
        hex::encode(nonce),
        hex::encode(ciphertext),
        hex::encode(tag)
    ))
}

pub fn decrypt_secret_json(encoded: &str) -> Result<Value, String> {
    let parts: Vec<&str> = encoded.split(':').collect();
    if parts.len() != 4 || parts[0] != "v1" {
        return Err("Invalid encrypted credential format".to_string());
    }
    let nonce = hex::decode(parts[1]).map_err(|e| e.to_string())?;
    let ciphertext = hex::decode(parts[2]).map_err(|e| e.to_string())?;
    let tag = hex::decode(parts[3]).map_err(|e| e.to_string())?;

    let key = secret_key_bytes();
    let mut mac = <HmacSha256 as Mac>::new_from_slice(&key).map_err(|e| e.to_string())?;
    mac.update(&nonce);
    mac.update(&ciphertext);
    let expected_tag = mac.finalize().into_bytes();
    if !constant_time_eq(&expected_tag, &tag) {
        return Err("Credential authentication failed (invalid RUSTFLOW_SECRET_KEY?)".to_string());
    }

    let mut nonce_arr = [0u8; 16];
    if nonce.len() != 16 {
        return Err("Invalid nonce length".to_string());
    }
    nonce_arr.copy_from_slice(&nonce);

    let mut plaintext = Vec::with_capacity(ciphertext.len());
    for (idx, chunk) in ciphertext.chunks(32).enumerate() {
        let block = keystream_block(&key, &nonce_arr, idx as u32);
        for (i, byte) in chunk.iter().enumerate() {
            plaintext.push(byte ^ block[i]);
        }
    }

    serde_json::from_slice(&plaintext).map_err(|e| e.to_string())
}

fn keystream_block(key: &[u8; 32], nonce: &[u8; 16], counter: u32) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(key);
    hasher.update(nonce);
    hasher.update(counter.to_le_bytes());
    let out = hasher.finalize();
    let mut block = [0u8; 32];
    block.copy_from_slice(&out[..32]);
    block
}

pub fn mask_secret_json(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut masked = Map::new();
            for (k, v) in map {
                let s = match v {
                    Value::String(st) => st.clone(),
                    other => other.to_string(),
                };
                let hint = if s.chars().count() <= 4 {
                    "••••".to_string()
                } else {
                    let tail: String = s
                        .chars()
                        .rev()
                        .take(4)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect();
                    format!("••••{tail}")
                };
                masked.insert(k.clone(), Value::String(hint));
            }
            Value::Object(masked)
        }
        _ => Value::Object(Map::new()),
    }
}

pub async fn init_schema_and_seed(db: &PgPool) -> Result<Uuid, sqlx::Error> {
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS users (
            id UUID PRIMARY KEY,
            email TEXT UNIQUE NOT NULL,
            name TEXT NOT NULL,
            password_hash TEXT NOT NULL,
            role TEXT NOT NULL DEFAULT 'editor',
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#,
    )
    .execute(db)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS sessions (
            token TEXT PRIMARY KEY,
            user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            expires_at TIMESTAMPTZ NOT NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#,
    )
    .execute(db)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS workspaces (
            id UUID PRIMARY KEY,
            name TEXT NOT NULL,
            slug TEXT UNIQUE NOT NULL,
            settings JSONB NOT NULL DEFAULT '{}'::jsonb,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#,
    )
    .execute(db)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS workspace_members (
            workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
            user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            role TEXT NOT NULL DEFAULT 'editor',
            PRIMARY KEY (workspace_id, user_id)
        )
        "#,
    )
    .execute(db)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS workflows (
            id UUID PRIMARY KEY,
            workspace_id UUID REFERENCES workspaces(id) ON DELETE CASCADE,
            name TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            tags JSONB NOT NULL DEFAULT '[]'::jsonb,
            active BOOLEAN NOT NULL DEFAULT FALSE,
            nodes JSONB NOT NULL,
            connections JSONB NOT NULL DEFAULT '[]'::jsonb,
            settings JSONB NOT NULL DEFAULT '{}'::jsonb,
            last_scheduled_at TIMESTAMPTZ,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#,
    )
    .execute(db)
    .await?;

    for alter in [
        "ALTER TABLE workflows ADD COLUMN IF NOT EXISTS workspace_id UUID REFERENCES workspaces(id) ON DELETE CASCADE",
        "ALTER TABLE workflows ADD COLUMN IF NOT EXISTS description TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE workflows ADD COLUMN IF NOT EXISTS tags JSONB NOT NULL DEFAULT '[]'::jsonb",
        "ALTER TABLE workflows ADD COLUMN IF NOT EXISTS active BOOLEAN NOT NULL DEFAULT FALSE",
        "ALTER TABLE workflows ADD COLUMN IF NOT EXISTS connections JSONB NOT NULL DEFAULT '[]'::jsonb",
        "ALTER TABLE workflows ADD COLUMN IF NOT EXISTS settings JSONB NOT NULL DEFAULT '{}'::jsonb",
        "ALTER TABLE workflows ADD COLUMN IF NOT EXISTS last_scheduled_at TIMESTAMPTZ",
    ] {
        sqlx::query(alter).execute(db).await?;
    }

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS executions (
            id UUID PRIMARY KEY,
            workflow_id UUID NOT NULL REFERENCES workflows(id) ON DELETE CASCADE,
            workspace_id UUID,
            trigger_mode TEXT NOT NULL DEFAULT 'webhook',
            status TEXT NOT NULL,
            retry_count INT NOT NULL DEFAULT 0,
            duration_ms BIGINT NOT NULL DEFAULT 0,
            output JSONB NOT NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#,
    )
    .execute(db)
    .await?;

    for alter in [
        "ALTER TABLE executions ADD COLUMN IF NOT EXISTS workspace_id UUID",
        "ALTER TABLE executions ADD COLUMN IF NOT EXISTS trigger_mode TEXT NOT NULL DEFAULT 'webhook'",
        "ALTER TABLE executions ADD COLUMN IF NOT EXISTS retry_count INT NOT NULL DEFAULT 0",
        "ALTER TABLE executions ADD COLUMN IF NOT EXISTS duration_ms BIGINT NOT NULL DEFAULT 0",
    ] {
        sqlx::query(alter).execute(db).await?;
    }

    sqlx::query(
        "CREATE INDEX IF NOT EXISTS idx_executions_workflow_created ON executions (workflow_id, created_at DESC)",
    )
    .execute(db)
    .await?;

    sqlx::query(
        "CREATE INDEX IF NOT EXISTS idx_executions_workspace_created ON executions (workspace_id, created_at DESC)",
    )
    .execute(db)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS credentials (
            id UUID PRIMARY KEY,
            workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
            name TEXT NOT NULL,
            cred_type TEXT NOT NULL,
            encrypted_data TEXT NOT NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#,
    )
    .execute(db)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS variables (
            id UUID PRIMARY KEY,
            workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
            key TEXT NOT NULL,
            value TEXT NOT NULL,
            is_secret BOOLEAN NOT NULL DEFAULT FALSE,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            UNIQUE (workspace_id, key)
        )
        "#,
    )
    .execute(db)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS data_tables (
            id UUID PRIMARY KEY,
            workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
            name TEXT NOT NULL,
            columns JSONB NOT NULL DEFAULT '[]'::jsonb,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            UNIQUE (workspace_id, name)
        )
        "#,
    )
    .execute(db)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS data_rows (
            id UUID PRIMARY KEY,
            table_id UUID NOT NULL REFERENCES data_tables(id) ON DELETE CASCADE,
            data JSONB NOT NULL DEFAULT '{}'::jsonb,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#,
    )
    .execute(db)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS ai_memory (
            id UUID PRIMARY KEY,
            workspace_id UUID NOT NULL,
            session_key TEXT NOT NULL,
            role TEXT NOT NULL,
            content TEXT NOT NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#,
    )
    .execute(db)
    .await?;

    sqlx::query(
        "CREATE INDEX IF NOT EXISTS idx_ai_memory_session ON ai_memory (workspace_id, session_key, created_at DESC)",
    )
    .execute(db)
    .await?;

    // Ensure default workspace exists
    let default_ws_id: Uuid =
        if let Some((ws_id,)) = sqlx::query_as::<_, (Uuid,)>("SELECT id FROM workspaces ORDER BY created_at ASC LIMIT 1")
            .fetch_optional(db)
            .await?
        {
            ws_id
        } else {
            let ws_id = Uuid::new_v4();
            sqlx::query(
                r#"
                INSERT INTO workspaces (id, name, slug, settings)
                VALUES ($1, 'Default Workspace', 'default', '{"timezone":"UTC","max_execution_seconds":60}'::jsonb)
                "#,
            )
            .bind(ws_id)
            .execute(db)
            .await?;
            ws_id
        };

    // Ensure default owner user exists
    let user_count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM users")
        .fetch_one(db)
        .await?;
    if user_count.0 == 0 {
        let admin_id = Uuid::new_v4();
        let hash = hash_password("rustflow123");
        sqlx::query(
            r#"
            INSERT INTO users (id, email, name, password_hash, role)
            VALUES ($1, 'admin@rustflow.local', 'Workspace Owner', $2, 'owner')
            "#,
        )
        .bind(admin_id)
        .bind(hash)
        .execute(db)
        .await?;

        sqlx::query(
            "INSERT INTO workspace_members (workspace_id, user_id, role) VALUES ($1, $2, 'owner') ON CONFLICT DO NOTHING",
        )
        .bind(default_ws_id)
        .bind(admin_id)
        .execute(db)
        .await?;
    }

    // Backfill legacy workflows and executions into default workspace
    sqlx::query("UPDATE workflows SET workspace_id = $1 WHERE workspace_id IS NULL")
        .bind(default_ws_id)
        .execute(db)
        .await?;

    sqlx::query("UPDATE executions SET workspace_id = $1 WHERE workspace_id IS NULL")
        .bind(default_ws_id)
        .execute(db)
        .await?;

    Ok(default_ws_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn password_hash_and_verify() {
        let h = hash_password("s3cr3t!");
        assert!(verify_password("s3cr3t!", &h));
        assert!(!verify_password("wrong", &h));
    }

    #[test]
    fn credential_encrypt_decrypt_roundtrip() {
        let payload = json!({ "apiKey": "sk-test-1234567890", "org": "acme" });
        let enc = encrypt_secret_json(&payload).unwrap();
        assert!(!enc.contains("sk-test-1234567890"));
        let dec = decrypt_secret_json(&enc).unwrap();
        assert_eq!(dec, payload);
        let masked = mask_secret_json(&dec);
        assert_eq!(masked["apiKey"], "••••7890");
    }
}
