#ifndef BILIMUSIC_BRIDGE_H
#define BILIMUSIC_BRIDGE_H

char *bilimusic_open(const char *directory);
char *bilimusic_call(const char *request);
void bilimusic_free(char *response);

#ifdef __ANDROID__
int bilimusic_restore_account(const char *credential);
char *bilimusic_export_account(void);
void bilimusic_free_account(char *credential);
#endif

#endif
