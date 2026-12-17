# VEIL documentation

VEIL lets a model choose a browser action while your application holds the private value needed to carry it out. Start with a field in your workflow. Which label can the model see? Which value must stay in application custody? Which form may receive it?

## Build an integration

- **Try a protected fill.** Follow a synthetic case reference from a support desk’s vault to its search form. Inspect the model request and the action the adapter executed. [Run the quickstart](../sdk/docs/quickstart.md)
- **Define private data.** Use field labels for research aliases, a pattern for lot numbers in dispatch notes, or a registered handle for a known account reference. [Write a workflow policy](../sdk/docs/sensitivity-policy.md)
- **Authorize the destination.** Bind a provider-backed password to a session, field, and form destination. [Integrate a secret provider](../sdk/docs/register-a-provider.md)
- **Choose a language.** Use Rust for the browser worker or call the privacy core from Python or C. [Use VEIL in your application](../sdk/docs/quickstart.md#use-veil-in-your-application)

## Understand the evidence

See how the gym checks both an authorized action and a refusal, and how a planted regression tests the observer itself. [Testing philosophy](../sdk/docs/testing-philosophy.md)

To see what the model receives after a page echoes a filled password, compare the raw Chromium observation with the next projected request. [Reproduce the browser echo test](../sdk/docs/testing-philosophy.md#delayed-browser-echoes)

For sign-in and tool calls, compare what the identity provider allowed, what the protected service received, and what reached the caller. [Read the authentication gym results](../sdk/docs/authentication-gym.md#read-a-verified-run)

The [architecture walkthrough](../sdk/docs/architecture.md) traces the decision and the value through the SDK. The [healthcare case study](../sdk/docs/medical-phi.md) reports what the synthetic portal and cohort tests measured.
