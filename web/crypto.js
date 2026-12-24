(() => {
  "use strict";

  const DB_NAME = "rustflow_zk_keystore";
  const STORE_NAME = "device_keys";

  function openKeyDb() {
    return new Promise((resolve, reject) => {
      const req = indexedDB.open(DB_NAME, 1);
      req.onupgradeneeded = () => {
        const db = req.result;
        if (!db.objectStoreNames.contains(STORE_NAME)) {
          db.createObjectStore(STORE_NAME);
        }
      };
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => reject(req.error);
    });
  }

  async function idbGet(key) {
    const db = await openKeyDb();
    return new Promise((resolve, reject) => {
      const tx = db.transaction(STORE_NAME, "readonly");
      const req = tx.objectStore(STORE_NAME).get(key);
      req.onsuccess = () => resolve(req.result || null);
      req.onerror = () => reject(req.error);
    });
  }

  async function idbPut(key, val) {
    const db = await openKeyDb();
    return new Promise((resolve, reject) => {
      const tx = db.transaction(STORE_NAME, "readwrite");
      tx.objectStore(STORE_NAME).put(val, key);
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
    });
  }

  function bufToB64(buf) {
    const bytes = new Uint8Array(buf);
    let bin = "";
    for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
    return btoa(bin);
  }

  function b64ToBuf(b64) {
    const bin = atob(b64);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    return bytes.buffer;
  }

  async function deriveBackupWrappingKey(passphrase, saltBytes) {
    const enc = new TextEncoder();
    const baseKey = await crypto.subtle.importKey(
      "raw",
      enc.encode(passphrase),
      "PBKDF2",
      false,
      ["deriveKey"]
    );
    return crypto.subtle.deriveKey(
      { name: "PBKDF2", salt: saltBytes, iterations: 310000, hash: "SHA-256" },
      baseKey,
      { name: "AES-GCM", length: 256 },
      false,
      ["wrapKey", "unwrapKey"]
    );
  }

  /**
   * Generates an RSA-OAEP 2048-bit SHA-256 keypair on the user's device.
   * If recoveryPassphrase is provided, produces an encrypted PKCS8 recovery bundle
   * and immediately re-imports the private key into IndexedDB as non-extractable.
   */
  async function generateAndStoreIdentityKeypair(userId, recoveryPassphrase = "") {
    if (!window.crypto?.subtle) {
      throw new Error("Web Crypto API requires HTTPS or localhost");
    }

    const extractableForBackup = Boolean(recoveryPassphrase && recoveryPassphrase.length >= 8);
    const kp = await crypto.subtle.generateKey(
      {
        name: "RSA-OAEP",
        modulusLength: 2048,
        publicExponent: new Uint8Array([1, 0, 1]),
        hash: "SHA-256",
      },
      extractableForBackup,
      ["wrapKey", "unwrapKey"]
    );

    const spkiBuf = await crypto.subtle.exportKey("spki", kp.publicKey);
    const publicKeyB64 = bufToB64(spkiBuf);

    let recoveryBundle = null;
    let nonExtractablePrivate = kp.privateKey;

    if (extractableForBackup) {
      const salt = crypto.getRandomValues(new Uint8Array(16));
      const iv = crypto.getRandomValues(new Uint8Array(12));
      const wrapKey = await deriveBackupWrappingKey(recoveryPassphrase, salt);
      const wrappedPriv = await crypto.subtle.wrapKey(
        "pkcs8",
        kp.privateKey,
        wrapKey,
        { name: "AES-GCM", iv }
      );

      recoveryBundle = {
        format: "rustflow-zk-recovery-v1",
        alg: "RSA-OAEP-2048 + PBKDF2-SHA256-310k + AES-256-GCM",
        created_at: new Date().toISOString(),
        public_key_spki: publicKeyB64,
        salt_b64: bufToB64(salt),
        iv_b64: bufToB64(iv),
        wrapped_private_key_b64: bufToB64(wrappedPriv),
      };

      // Re-import as non-extractable before persisting in IndexedDB
      const pkcs8 = await crypto.subtle.exportKey("pkcs8", kp.privateKey);
      nonExtractablePrivate = await crypto.subtle.importKey(
        "pkcs8",
        pkcs8,
        { name: "RSA-OAEP", hash: "SHA-256" },
        false,
        ["unwrapKey"]
      );
      new Uint8Array(pkcs8).fill(0);
    }

    await idbPut(`idkey:${userId}`, {
      publicKey: kp.publicKey,
      privateKey: nonExtractablePrivate,
      publicKeyB64,
    });

    return { publicKeyB64, recoveryBundle };
  }

  async function restoreIdentityFromBackup(userId, bundle, passphrase) {
    if (!bundle || bundle.format !== "rustflow-zk-recovery-v1") {
      throw new Error("Unsupported recovery kit format");
    }
    const salt = new Uint8Array(b64ToBuf(bundle.salt_b64));
    const iv = new Uint8Array(b64ToBuf(bundle.iv_b64));
    const wrapKey = await deriveBackupWrappingKey(passphrase, salt);

    const privateKey = await crypto.subtle.unwrapKey(
      "pkcs8",
      b64ToBuf(bundle.wrapped_private_key_b64),
      wrapKey,
      { name: "AES-GCM", iv },
      { name: "RSA-OAEP", hash: "SHA-256" },
      false,
      ["unwrapKey"]
    );

    const publicKey = await crypto.subtle.importKey(
      "spki",
      b64ToBuf(bundle.public_key_spki),
      { name: "RSA-OAEP", hash: "SHA-256" },
      true,
      ["wrapKey"]
    );

    await idbPut(`idkey:${userId}`, {
      publicKey,
      privateKey,
      publicKeyB64: bundle.public_key_spki,
    });

    return bundle.public_key_spki;
  }

  async function getLocalIdentity(userId) {
    return idbGet(`idkey:${userId}`);
  }

  async function importPublicKey(spkiB64) {
    return crypto.subtle.importKey(
      "spki",
      b64ToBuf(spkiB64),
      { name: "RSA-OAEP", hash: "SHA-256" },
      true,
      ["wrapKey"]
    );
  }

  async function generateWorkspaceDataKey() {
    return crypto.subtle.generateKey(
      { name: "AES-GCM", length: 256 },
      true,
      ["encrypt", "decrypt"]
    );
  }

  async function wrapWorkspaceKeyForMembers(wdek, membersWithPublicKeys) {
    const envelopes = [];
    for (const m of membersWithPublicKeys) {
      if (!m.public_key) continue;
      const pub = await importPublicKey(m.public_key);
      const wrapped = await crypto.subtle.wrapKey("raw", wdek, pub, { name: "RSA-OAEP" });
      envelopes.push({
        user_id: m.user_id,
        wrapped_key: bufToB64(wrapped),
      });
    }
    return envelopes;
  }

  async function unwrapWorkspaceKey(userId, wrappedKeyB64) {
    const id = await getLocalIdentity(userId);
    if (!id?.privateKey) {
      throw new Error("Device private key not found in IndexedDB. Generate or restore your Recovery Kit.");
    }
    return crypto.subtle.unwrapKey(
      "raw",
      b64ToBuf(wrappedKeyB64),
      id.privateKey,
      { name: "RSA-OAEP" },
      { name: "AES-GCM", length: 256 },
      true,
      ["encrypt", "decrypt"]
    );
  }

  async function encryptJson(wdek, obj) {
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const encoded = new TextEncoder().encode(JSON.stringify(obj));
    const ct = await crypto.subtle.encrypt({ name: "AES-GCM", iv }, wdek, encoded);
    return {
      ciphertext: bufToB64(ct),
      iv: bufToB64(iv),
    };
  }

  async function decryptJson(wdek, ciphertextB64, ivB64) {
    const pt = await crypto.subtle.decrypt(
      { name: "AES-GCM", iv: new Uint8Array(b64ToBuf(ivB64)) },
      wdek,
      b64ToBuf(ciphertextB64)
    );
    return JSON.parse(new TextDecoder().decode(pt));
  }

  window.RustFlowZK = {
    generateAndStoreIdentityKeypair,
    restoreIdentityFromBackup,
    getLocalIdentity,
    generateWorkspaceDataKey,
    wrapWorkspaceKeyForMembers,
    unwrapWorkspaceKey,
    encryptJson,
    decryptJson,
  };
})();
