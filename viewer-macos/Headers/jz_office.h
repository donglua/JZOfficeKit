#ifndef JZ_OFFICE_H
#define JZ_OFFICE_H

#include <stdint.h>
#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct {
    char* data;
    char* error;
} JZStringResult;

typedef struct {
    uint8_t* data;
    size_t len;
    char* error;
} JZBytesResult;

JZStringResult jz_office_parse_path(const char* path_utf8);
JZStringResult jz_office_parse_first_viewport(const char* path_utf8);
JZStringResult jz_office_metadata_path(const char* path_utf8);
JZStringResult jz_office_prewarm_search_index(const char* path_utf8);
JZStringResult jz_office_search_path(const char* path_utf8, const char* query_utf8);
JZBytesResult jz_office_read_part(const char* path_utf8, const char* part_utf8);
void jz_office_evict_cache(const char* path_utf8);
void jz_office_clear_cache(void);
void jz_office_free_string(char* ptr);
void jz_office_free_bytes(uint8_t* ptr, size_t len);

JZStringResult jz_office_annotation_sidecar_load(const char* sidecar_path_utf8);
JZStringResult jz_office_annotation_sidecar_save(const char* sidecar_path_utf8, const char* sidecar_json_utf8);
JZStringResult jz_office_annotation_capture_docx(const char* doc_path_utf8, const char* locator_json_utf8, uint32_t start_char, uint32_t end_char);
JZStringResult jz_office_annotation_capture_xlsx(const char* doc_path_utf8, const char* locator_json_utf8, uint32_t start_char, uint32_t end_char);
JZStringResult jz_office_annotation_capture_pptx(const char* doc_path_utf8, const char* locator_json_utf8, uint32_t start_char, uint32_t end_char);
JZStringResult jz_office_annotation_pdf_anchor(uint32_t page_index, const char* rects_json_utf8, const char* quote_utf8);
JZStringResult jz_office_annotation_insert(const char* sidecar_json_utf8, const char* annotation_json_utf8);
JZStringResult jz_office_annotation_update_body(const char* sidecar_json_utf8, const char* id_utf8, const char* body_utf8, const char* modified_at_utf8);
JZStringResult jz_office_annotation_reply(const char* sidecar_json_utf8, const char* id_utf8, const char* reply_json_utf8);
JZStringResult jz_office_annotation_set_status(const char* sidecar_json_utf8, const char* id_utf8, const char* status_utf8, const char* modified_at_utf8);
JZStringResult jz_office_annotation_soft_delete(const char* sidecar_json_utf8, const char* id_utf8, const char* modified_at_utf8);
JZStringResult jz_office_annotations_relocate(const char* doc_path_utf8, const char* sidecar_json_utf8);

#ifdef __cplusplus
}
#endif

#endif /* JZ_OFFICE_H */
