import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { Miniflare, convertV4MiniflareOptions } from "miniflare";

const mf = new Miniflare(convertV4MiniflareOptions({
  compatibilityDate: "2025-11-01",
  modules: [
    { type: "ESModule", path: "main.js", contents: `
      import { initSync, check } from "./glue.js";
      import wasm from "./contract.wasm";
      export default { async fetch(request, env) {
        initSync({ module: wasm });
        const [binding, expected] = await request.json();
        return new Response(null, { status: await check(env, binding, expected) ? 204 : 500 });
      }};
    ` },
    { type: "ESModule", path: "glue.js", contents: await readFile("glue.js", "utf8") },
    { type: "CompiledWasm", path: "contract.wasm", contents: await readFile("contract.wasm") },
  ],
  bindings: { DEPLOYMENT: "fixture-password-deployment" },
  secretsStoreSecrets: { STORED: { store_id: "fixture", secret_name: "password" } },
}));

async function verify(binding, expected) {
  const response = await mf.dispatchFetch("http://fixture.test/", {
    method: "POST", body: JSON.stringify([binding, expected]),
  });
  assert.equal(response.status, 204, binding);
  assert.equal(await response.text(), "");
}

try {
  const api = (await mf.getSecretsStoreSecretAPI("STORED"))();
  const id = await api.create("fixture-password-v1");
  await verify("STORED", "fixture-password-v1");
  await api.update("fixture-password-v2", id);
  await verify("STORED", "fixture-password-v2");
  await verify("DEPLOYMENT", "fixture-password-deployment");
  await verify("ABSENT", null);
  await api.delete(id);
  await verify("STORED", null);
} finally {
  await mf.dispose();
}
