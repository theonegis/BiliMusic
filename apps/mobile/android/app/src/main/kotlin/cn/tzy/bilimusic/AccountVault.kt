package cn.tzy.bilimusic

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.AtomicFile
import java.io.File
import java.io.FileNotFoundException
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** The credential file holds only a version byte, IV and authenticated ciphertext. */
internal class AccountVault(context: Context) {
    private val credential = File(context.noBackupFilesDir, "bilimusic-account-v1")
    private val file = AtomicFile(credential)

    fun hasRecord(): Boolean = credential.exists() || File(credential.path + ".bak").exists()

    fun read(): ByteArray? = runCatching {
        val envelope = file.openRead().use { stream ->
            val length = stream.channel.size()
            if (length !in (1L + IV_LENGTH + TAG_LENGTH)..MAX_ENVELOPE) return null
            stream.readBytes()
        }
        if (envelope[0] != VERSION) return null
        val key = keys().getKey(ALIAS, null) as? SecretKey ?: return null
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(TAG_LENGTH * 8, envelope, 1, IV_LENGTH))
        cipher.updateAAD(aad)
        cipher.doFinal(envelope, 1 + IV_LENGTH, envelope.size - 1 - IV_LENGTH)
    }.getOrNull()

    fun save(plaintext: ByteArray): Boolean = runCatching {
        require(plaintext.size <= MAX_ENVELOPE - 1 - IV_LENGTH - TAG_LENGTH)
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, encryptionKey())
        cipher.updateAAD(aad)
        check(cipher.iv.size == IV_LENGTH)
        val envelope = byteArrayOf(VERSION) + cipher.iv + cipher.doFinal(plaintext)
        val output = file.startWrite()
        try {
            output.write(envelope)
            file.finishWrite(output)
        } catch (failure: Exception) {
            file.failWrite(output)
            throw failure
        }
        file.readFully().contentEquals(envelope)
    }.getOrDefault(false)

    fun clear(): Boolean {
        val removed = runCatching {
            file.delete()
            try {
                file.openRead().close()
                false
            } catch (_: FileNotFoundException) {
                !hasRecord()
            }
        }.getOrDefault(false)
        val keyRemoved = runCatching {
            keys().apply { deleteEntry(ALIAS) }.containsAlias(ALIAS).not()
        }.getOrDefault(false)
        return removed || keyRemoved
    }

    private fun encryptionKey(): SecretKey {
        val existing = keys().getKey(ALIAS, null) as? SecretKey
        if (existing != null) return existing
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE).run {
            init(
                KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                    .setKeySize(256)
                    .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                    .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                    .build(),
            )
            generateKey()
        }
    }

    private fun keys(): KeyStore = KeyStore.getInstance(KEYSTORE).apply { load(null) }

    private companion object {
        const val VERSION: Byte = 1
        const val MAX_ENVELOPE = 32L * 1024
        const val IV_LENGTH = 12
        const val TAG_LENGTH = 16
        const val KEYSTORE = "AndroidKeyStore"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val ALIAS = "cn.tzy.bilimusic.account.v1"
        val aad = ALIAS.encodeToByteArray()
    }
}
