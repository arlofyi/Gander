package fyi.arlo.gander.core.data.update

/**
 * The signed test vectors in `src/test/resources/update/`: manifests signed with a throw-away
 * P-256 TEST key (`openssl dgst -sha256 -sign`), its public half `test-key.pub.pem`, and an
 * unrelated key `other-key.pub.pem`. The test private key was discarded; the real release key
 * never comes near the repository. To add a vector, make a new test key and re-sign them all.
 */
object UpdateVectors {
    fun bytes(name: String): ByteArray =
        requireNotNull(UpdateVectors::class.java.getResourceAsStream("/update/$name")) { "missing vector $name" }
            .use { it.readBytes() }

    fun text(name: String): String = bytes(name).decodeToString()

    val testVerifier: ManifestVerifier get() = ManifestVerifier.fromPem(text("test-key.pub.pem"))
    val otherVerifier: ManifestVerifier get() = ManifestVerifier.fromPem(text("other-key.pub.pem"))
}
