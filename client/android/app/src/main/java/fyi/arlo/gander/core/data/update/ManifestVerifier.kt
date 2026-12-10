package fyi.arlo.gander.core.data.update

import java.security.KeyFactory
import java.security.PublicKey
import java.security.Signature
import java.security.interfaces.ECPublicKey
import java.security.spec.X509EncodedKeySpec
import java.util.Base64

/**
 * Checks the release manifest's signature: ECDSA P-256 over SHA-256, DER encoded, over the exact
 * manifest bytes (self-update spec). Any one of the compiled-in keys may have signed it (key
 * rotation). Nothing in the manifest is read before this says yes.
 */
class ManifestVerifier(private val keys: List<PublicKey>) {

    init {
        require(keys.isNotEmpty()) { "no update keys" }
    }

    fun verify(data: ByteArray, signature: ByteArray): Boolean {
        if (signature.isEmpty() || signature.size > MAX_SIGNATURE) return false
        return keys.any { key ->
            runCatching {
                Signature.getInstance(ALGORITHM).run {
                    initVerify(key)
                    update(data)
                    verify(signature)
                }
            }.getOrDefault(false)
        }
    }

    companion object {
        const val ALGORITHM = "SHA256withECDSA"

        /** A DER ECDSA P-256 signature is at most 72 bytes. */
        private const val MAX_SIGNATURE = 128

        /** Keys as comma-separated base64 SPKI DER (the `BuildConfig.UPDATE_KEYS` form). */
        fun fromBase64List(list: String): ManifestVerifier =
            ManifestVerifier(list.split(',').map { it.trim() }.filter { it.isNotEmpty() }.map(::decodeKey))

        /** One key from a `-----BEGIN PUBLIC KEY-----` PEM file. */
        fun fromPem(pem: String): ManifestVerifier = fromBase64List(
            pem.lineSequence().map { it.trim() }.filter { it.isNotEmpty() && !it.startsWith("-----") }.joinToString(""),
        )

        private fun decodeKey(base64: String): PublicKey {
            val key = KeyFactory.getInstance("EC").generatePublic(X509EncodedKeySpec(Base64.getDecoder().decode(base64)))
            require(key is ECPublicKey && key.params.curve.field.fieldSize == 256) { "update key is not P-256" }
            return key
        }
    }
}
