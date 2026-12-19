import { registerHooks } from 'node:module';

// Node 24 strips TS types but needs an extension for Worker-style imports.
registerHooks({
  resolve(name, context, next) {
    return next(/^\.\.?\//.test(name) && !name.endsWith('.ts') ? name + '.ts' : name, context);
  },
});

export async function request(handler, path, params) {
  const url = new URL(path, 'https://worker.test');
  url.search = new URLSearchParams(params);
  const response = await handler({ url, request: new Request(url), requestId: 'test' });
  return { status: response.status, data: await response.json() };
}
