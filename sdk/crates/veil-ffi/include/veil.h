/* VEIL C ABI (veil-ffi). The pure privacy core: project the sanitized state, authorize an action
 * against a grant, classify a field by policy, test a cohort for k-anonymity. String arguments are NUL-terminated UTF-8. Functions returning char * allocate a JSON string
 * that the caller releases with veil_string_free. Errors, bad input and internal panics return {"error":"..."}; the boundary
 * never unwinds. Nothing here holds plaintext or drives a browser. ABI version: 1. */
#ifndef VEIL_H
#define VEIL_H
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

uint32_t veil_abi_version(void);
void     veil_string_free(char *ptr);

/* {"allow":true,"sink":{...},"consume":bool} | {"allow":false,"refusal":"..."} | {"error":"..."} */
char *veil_grant_authorize(const char *grant_json, const char *observation_json);

/* policy_src is VEIL policy text and field is a plain field label.
 * {"matched":bool,"sensitivity":string|null,"in_qi_set":bool} | {"error":"..."} */
char *veil_policy_classify(const char *policy_src, const char *field);

/* A top-level message selects subject, body and optional sender_name. message_vocabulary
 * takes words, exclusions and include_sender_name. For messages include_report:true returns
 * {"request":projected,"report":rule_counts}. Otherwise returns the projected request JSON | {"error":"..."}
 * config: {"payer":..,"tokens":[[value,handle]],"policy":src|null,"page_text_aware":bool,
 *          "sensitive_patterns":[regex,...],"crawl":json,"theta":float,"floor":int} */
char *veil_project(const char *request_json, const char *config_json);

/* cohort: {"attributes":[..],"records":[{attr:val,..},..]}
 * returns {"min_k":n,"distinct":n,"unique":n,"total":n} | {"error":"..."} */
char *veil_kanon_classes(const char *cohort_json);

#ifdef __cplusplus
}
#endif
#endif /* VEIL_H */
