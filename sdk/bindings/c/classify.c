#include <stdio.h>
#include "veil.h"

int main(void) {
    if (veil_abi_version() != 1) {
        fputs("Expected VEIL ABI version 1\n", stderr);
        return 1;
    }
    char *result = veil_policy_classify("default withhold\n\"Case reference\" identifier", "Case reference");
    if (result == NULL) {
        return 1;
    }
    puts(result);
    veil_string_free(result);
    return 0;
}
