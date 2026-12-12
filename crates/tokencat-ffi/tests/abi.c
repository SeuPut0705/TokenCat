/* Compile as C or C++ and link the built library. Default mode is offline.
 * Use --start only with an isolated home and an ephemeral loopback port. */
#include "tokencat.h"
#undef NDEBUG
#include <assert.h>
#include <stdio.h>
#include <string.h>

#ifdef _WIN32
#include <windows.h>
#else
#include <unistd.h>
#endif

static void snapshot(const char *json, void *data) {
    if (json && strstr(json, "\"schema_version\"")) {
        *(int *)data = 1;
    }
}

int main(int argc, char **argv) {
    char *error = NULL;
    char *report = NULL;
    printf("TokenCat %s\n", tokencat_version());
    tokencat_handle_startup_args(0, NULL, NULL);
    tokencat_string_free(NULL);
    tokencat_shutdown(NULL);
    assert(tokencat_check_update_json(NULL, &error) == NULL && error);
    tokencat_string_free(error);
    assert(tokencat_apply_update(NULL, NULL, NULL, &error) != 0 && error);
    tokencat_string_free(error);
    int32_t status = tokencat_run_self_test(&report);
    assert(report);
    puts(report);
    tokencat_string_free(report);
    if (status || argc != 2 || strcmp(argv[1], "--start") != 0) {
        return status;
    }

    TokenCatHandle *handle = tokencat_start(&error);
    if (!handle) {
        if (error) {
            puts(error);
            tokencat_string_free(error);
        }
        return 1;
    }
    assert(!error);
    int received = 0;
    tokencat_set_snapshot_callback(handle, snapshot, &received);
    char *config = tokencat_config_json(handle);
    assert(config && strstr(config, "\"bind_addr\""));
    tokencat_string_free(config);
    assert(tokencat_save_config_json(handle, "invalid", &error) != 0 && error);
    tokencat_string_free(error);
    char *state = tokencat_snapshot_json(handle);
    assert(state && strstr(state, tokencat_version()));
    tokencat_string_free(state);
#ifdef _WIN32
    Sleep(2000);
#else
    sleep(2);
#endif
    tokencat_set_snapshot_callback(handle, NULL, NULL);
    assert(received);
    char *metrics = tokencat_metrics_json(handle);
    assert(metrics && strstr(metrics, "\"cpu_percent\""));
    puts(metrics);
    tokencat_string_free(metrics);
    tokencat_shutdown(handle);
    return 0;
}
