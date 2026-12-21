#ifndef LLIME_CORE_H
#define LLIME_CORE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct LlimeHandle LlimeHandle;
typedef void (*LlimeAsyncCallback)(void *ctx, const char *snapshot_json);

LlimeHandle *llime_runtime_new(void);
LlimeHandle *llime_runtime_new_in_memory(void);
void llime_runtime_free(LlimeHandle *handle);
void llime_string_free(char *ptr);

void llime_set_async_callback(LlimeHandle *handle, void *ctx, LlimeAsyncCallback cb);

char *llime_handle_key_json(LlimeHandle *handle, const char *key_event_json);
char *llime_handle_key_fast(
    LlimeHandle *handle,
    const char *key,
    const char *text,
    uint8_t mods_mask,
    bool is_modifier_tap
);
char *llime_get_snapshot_json(LlimeHandle *handle);
char *llime_reset_composition(LlimeHandle *handle);
char *llime_toggle_expand(LlimeHandle *handle);
char *llime_select_candidate(LlimeHandle *handle, size_t abs_index);

char *llime_get_config_json(LlimeHandle *handle);
bool llime_update_config_json(LlimeHandle *handle, const char *config_json);
bool llime_reload_from_disk(LlimeHandle *handle);

char *llime_get_active_theme_json(LlimeHandle *handle);
char *llime_list_themes_json(LlimeHandle *handle);
char *llime_list_themes_full_json(LlimeHandle *handle);
char *llime_get_themes_dir(LlimeHandle *handle);
char *llime_reload_themes_json(LlimeHandle *handle);
char *llime_import_theme_path(LlimeHandle *handle, const char *path);
char *llime_save_theme_json(LlimeHandle *handle, const char *theme_json);
char *llime_delete_theme(LlimeHandle *handle, const char *theme_id);
char *llime_export_theme_archive(LlimeHandle *handle, const char *theme_id, const char *dest_path);

char *llime_list_plugins_json(LlimeHandle *handle);
bool llime_set_plugin_enabled(LlimeHandle *handle, const char *plugin_id, bool enabled);
void llime_set_plugin_secret(LlimeHandle *handle, const char *plugin_id, const char *key, const char *value);

char *llime_list_vocab_json(LlimeHandle *handle);
char *llime_export_vocab_anki(LlimeHandle *handle);
char *llime_export_vocab_csv(LlimeHandle *handle);

size_t llime_import_gboard_tsv(LlimeHandle *handle, const char *content);
char *llime_export_gboard_tsv(LlimeHandle *handle);

void llime_clear_pending_auto_pair(LlimeHandle *handle);
bool llime_trigger_dict_sync(LlimeHandle *handle);
char *llime_get_dict_stats_json(LlimeHandle *handle);
char *llime_inject_external_translation(
    LlimeHandle *handle,
    const char *source_text,
    const char *source_lang,
    const char *target_lang,
    const char *translation,
    const char *provider_id
);

char *llime_clipboard_list_json(LlimeHandle *handle);
char *llime_clipboard_record_json(
    LlimeHandle *handle,
    const char *content_type,
    const char *text_content,
    const char *image_path,
    const char *source_app
);
char *llime_clipboard_toggle_pin_json(LlimeHandle *handle, const char *id);
char *llime_clipboard_delete_json(LlimeHandle *handle, const char *id);
char *llime_clipboard_clear_json(LlimeHandle *handle, bool include_pinned);

#ifdef __cplusplus
}
#endif

#endif /* LLIME_CORE_H */
