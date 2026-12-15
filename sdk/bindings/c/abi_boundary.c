#include <assert.h>
#include <stddef.h>
#include <string.h>
#include "veil.h"

static void check_error(char *json) {
    assert(json != NULL && strstr(json, "\"error\"") != NULL);
    veil_string_free(json);
}

int main(void) {
    const char invalid_utf8[] = {(char)0xff, 0};
    assert(veil_abi_version() == 1);
    veil_string_free(NULL);
    for (int i = 0; i < 64; ++i) {
        char *first = veil_policy_classify("field sensitive", "field");
        char *second = veil_kanon_classes("{\"attributes\":[],\"records\":[]}");
        assert(first && second && first != second);
        assert(strstr(first, "\"sensitivity\":\"sensitive\""));
        veil_string_free(first);
        assert(strstr(second, "\"total\":0"));
        veil_string_free(second);
        check_error(veil_grant_authorize(NULL, "{}"));
        check_error(veil_project("{}", invalid_utf8));
        check_error(veil_policy_classify(invalid_utf8, "field"));
        check_error(veil_kanon_classes("{"));
    }
    return 0;
}
