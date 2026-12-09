#include <jni.h>
#include <limits.h>
#include <stdlib.h>
#include <string.h>

#include "bilimusic_bridge.h"

static jbyteArray invoke(JNIEnv *env, jbyteArray input, char *(*operation)(const char *)) {
    if (input == NULL) return NULL;
    const jsize length = (*env)->GetArrayLength(env, input);
    char *text = calloc((size_t)length + 1, 1);
    if (text == NULL) return NULL;

    (*env)->GetByteArrayRegion(env, input, 0, length, (jbyte *)text);
    if ((*env)->ExceptionCheck(env)) {
        free(text);
        return NULL;
    }
    char *answer = operation(text);
    free(text);
    if (answer == NULL) return NULL;

    const size_t count = strlen(answer);
    jbyteArray result = count <= INT_MAX ? (*env)->NewByteArray(env, (jsize)count) : NULL;
    if (result != NULL) {
        (*env)->SetByteArrayRegion(env, result, 0, (jsize)count, (jbyte *)answer);
    }
    bilimusic_free(answer);
    return result;
}

JNIEXPORT jbyteArray JNICALL
Java_cn_tzy_bilimusic_NativeCore_openNative(JNIEnv *env, jobject instance, jbyteArray directory) {
    (void)instance;
    return invoke(env, directory, bilimusic_open);
}

JNIEXPORT jbyteArray JNICALL
Java_cn_tzy_bilimusic_NativeCore_callNative(JNIEnv *env, jobject instance, jbyteArray request) {
    (void)instance;
    return invoke(env, request, bilimusic_call);
}

JNIEXPORT jboolean JNICALL
Java_cn_tzy_bilimusic_NativeCore_restoreAccountNative(JNIEnv *env, jobject instance, jbyteArray input) {
    (void)instance;
    if (input == NULL) return JNI_FALSE;
    const jsize length = (*env)->GetArrayLength(env, input);
    char *text = calloc((size_t)length + 1, 1);
    if (text == NULL) return JNI_FALSE;
    (*env)->GetByteArrayRegion(env, input, 0, length, (jbyte *)text);
    const jboolean restored = !(*env)->ExceptionCheck(env) && bilimusic_restore_account(text)
        ? JNI_TRUE : JNI_FALSE;
    volatile char *bytes = text;
    for (jsize i = 0; i < length; i++) bytes[i] = 0;
    free(text);
    return restored;
}

JNIEXPORT jbyteArray JNICALL
Java_cn_tzy_bilimusic_NativeCore_exportAccountNative(JNIEnv *env, jobject instance) {
    (void)instance;
    char *text = bilimusic_export_account();
    if (text == NULL) return NULL;
    const size_t length = strlen(text);
    jbyteArray output = length <= INT_MAX ? (*env)->NewByteArray(env, (jsize)length) : NULL;
    if (output != NULL) (*env)->SetByteArrayRegion(env, output, 0, (jsize)length, (jbyte *)text);
    bilimusic_free_account(text);
    return output;
}
