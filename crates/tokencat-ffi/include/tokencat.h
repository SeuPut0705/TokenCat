#ifndef TOKENCAT_H
#define TOKENCAT_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/*
 * TokenCat native ABI (cdecl). All strings are NUL-terminated UTF-8.
 * Inputs are borrowed for the call. Every returned char * (including errors
 * and reports) is owned by the caller. Leave it unmodified and free it once
 * with tokencat_string_free. Free any previous result before reusing a slot.
 * Never free or modify a const char *. All out parameters are optional.
 * On success *out_error is NULL. On failure it receives a diagnostic.
 * JSON getters return NULL on failure. Status codes are zero on success.
 */
typedef struct TokenCatHandle TokenCatHandle;
void tokencat_string_free(char *ptr); /* NULL is OK. */
const char *tokencat_version(void); /* Static for the lifetime of the library. */

/*
 * Call from synchronous host threads. Start returns NULL on failure.
 * Calls may share a live handle. Finish all host calls before shutdown.
 * Shutdown waits for callbacks, stops collection and consumes the handle
 * exactly once. Passing NULL is harmless. Keep the library loaded until
 * shutdown returns and all owned strings have been freed.
 */
TokenCatHandle *tokencat_start(char **out_error);
void tokencat_shutdown(TokenCatHandle *handle);

char *tokencat_snapshot_json(const TokenCatHandle *handle); /* HubSnapshot */
/* cpu_percent, ram_percent and disk_percent (system volume), integers 0..100.
 * An unavailable or not yet sampled value is 0. */
char *tokencat_metrics_json(const TokenCatHandle *handle);

/*
 * The callback receives an initial HubSnapshot, then the latest changes
 * at most once per 200 ms, serially on background threads. The JSON is valid
 * only during the call. Copy it before dispatching to the UI thread.
 * Callbacks may use the read-only snapshot, metrics and config getters.
 * Return promptly. Never throw, block on the UI, change the registration
 * or call shutdown from a callback.
 *
 * Keep the function and user_data alive and thread-safe until replacement,
 * unregistration (cb == NULL) or shutdown returns. Each drains the previous
 * callback. A new callback may start before registration returns.
 */
typedef void (*TokenCatSnapshotCallback)(const char *snapshot_json, void *user_data);
void tokencat_set_snapshot_callback(TokenCatHandle *handle, TokenCatSnapshotCallback cb,
                                    void *user_data);

/* HubConfig. Save replaces the full config after validation. Get returns
 * the last saved settings. Restart the handle to reconfigure collectors. */
char *tokencat_config_json(const TokenCatHandle *handle);
int32_t tokencat_save_config_json(TokenCatHandle *handle, const char *config_json,
                                  char **out_error);

/* Blocking operations. Run off the UI thread. Check returns UpdateInfo.
 * Supply the absolute installed TokenCat.exe or .app (or its executable).
 * After successful apply, shut down and exit promptly for the relaunch. */
char *tokencat_check_update_json(const TokenCatHandle *handle, char **out_error);
int32_t tokencat_apply_update(const TokenCatHandle *handle, const char *target_exe_utf8,
                              const char *current_version_utf8, char **out_error);

/* Offline daemon and FFI checks. Returns an owned UTF-8 report via out_report. */
int32_t tokencat_run_self_test(char **out_report);
/* Run before single-instance checks and start. Waits for --after-update PID
 * and cleans up updater files on relaunch (including --updated-from VERSION). */
void tokencat_handle_startup_args(int32_t argc, const char *const *argv,
                                   const char *target_exe_utf8);

#ifdef __cplusplus
}
#endif
#endif /* TOKENCAT_H */
