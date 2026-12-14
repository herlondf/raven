// API dos scripts do Raven. Roda dentro do QuickJS, sem disco.
// O Rust chama __run(input, code, packages), depois __next()/__deliver(reply)
// para cada pm.sendRequest enfileirado, e por fim __finish() (JSON da saída).
"use strict";

globalThis.__libs = {};

function __run(input, code, packages) {
  const G = globalThis;
  const out = { request: null, env: {}, vars: {}, tests: [], logs: [], error: null, skip: false };
  const envData = Object.assign({}, input.env || {});
  const varsData = Object.assign({}, input.vars || {});
  packages = packages || {};
  let inTest = false;

  // ---------- utilidades ----------
  const fmt = (v) => {
    if (typeof v === "string") return JSON.stringify(v);
    if (v === undefined) return "undefined";
    try {
      const s = JSON.stringify(v);
      return s === undefined ? String(v) : s.length > 120 ? s.slice(0, 117) + "..." : s;
    } catch (e) {
      return String(v);
    }
  };
  const str = (v) => (typeof v === "string" ? v : v === undefined ? "undefined" : fmt(v));
  const errText = (e) =>
    e && e.message ? (e.name && e.name !== "Error" ? e.name + ": " : "") + e.message : String(e);
  const setError = (e) => {
    if (out.error === null) out.error = errText(e);
  };
  const deepEqual = (a, b) => {
    if (a === b) return true;
    if (typeof a !== typeof b || a === null || b === null || typeof a !== "object") {
      return Number.isNaN(a) && Number.isNaN(b);
    }
    if (Array.isArray(a) !== Array.isArray(b)) return false;
    const ka = Object.keys(a), kb = Object.keys(b);
    if (ka.length !== kb.length) return false;
    return ka.every((k) => Object.prototype.hasOwnProperty.call(b, k) && deepEqual(a[k], b[k]));
  };
  const typeOf = (v) => (v === null ? "null" : Array.isArray(v) ? "array" : typeof v);
  const getPath = (obj, path) => {
    const parts = Array.isArray(path) ? path : String(path).replace(/\[(\d+)\]/g, ".$1").split(".");
    let cur = obj;
    for (const p of parts) {
      if (cur === null || cur === undefined || !(Object(cur) instanceof Object) || !(p in Object(cur))) {
        return { found: false };
      }
      cur = cur[p];
    }
    return { found: true, value: cur };
  };
  const contains = (hay, needle) => {
    if (typeof hay === "string") return hay.includes(String(needle));
    if (Array.isArray(hay)) return hay.some((x) => deepEqual(x, needle));
    if (hay && typeof hay === "object" && needle && typeof needle === "object") {
      return Object.keys(needle).every((k) => deepEqual(hay[k], needle[k]));
    }
    return false;
  };
  const findKey = (obj, k) => Object.keys(obj).find((h) => h.toLowerCase() === String(k).toLowerCase());
  const dec = (s) => {
    try {
      return decodeURIComponent(String(s).replace(/\+/g, " "));
    } catch (e) {
      return String(s);
    }
  };

  class AssertionError extends Error {}

  // Asserção fora de test(): vira um teste com o próprio texto. Dentro: lança.
  const assert = (ok, message) => {
    if (inTest) {
      if (!ok) throw new AssertionError(message);
      return;
    }
    out.tests.push({ name: message.replace(/^esperado /, ""), passed: !!ok, error: ok ? null : message });
  };

  // ---------- expect (estilo Jest) ----------
  function expect(actual) {
    const make = (negate) => {
      const check = (cond, what) => {
        const ok = negate ? !cond : !!cond;
        assert(ok, `esperado ${fmt(actual)} ${negate ? "não " : ""}${what}`);
      };
      return {
        toBe: (e) => check(Object.is(actual, e), `ser ${fmt(e)}`),
        toEqual: (e) => check(deepEqual(actual, e), `igual a ${fmt(e)}`),
        toStrictEqual: (e) => check(deepEqual(actual, e), `igual a ${fmt(e)}`),
        toBeTruthy: () => check(!!actual, "ser verdadeiro"),
        toBeFalsy: () => check(!actual, "ser falso"),
        toBeDefined: () => check(actual !== undefined, "estar definido"),
        toBeUndefined: () => check(actual === undefined, "ser undefined"),
        toBeNull: () => check(actual === null, "ser null"),
        toContain: (e) => check(contains(actual, e), `conter ${fmt(e)}`),
        toMatch: (re) => check(new RegExp(re).test(String(actual)), `casar com ${re}`),
        toBeGreaterThan: (n) => check(actual > n, `ser maior que ${n}`),
        toBeGreaterThanOrEqual: (n) => check(actual >= n, `ser maior ou igual a ${n}`),
        toBeLessThan: (n) => check(actual < n, `ser menor que ${n}`),
        toBeLessThanOrEqual: (n) => check(actual <= n, `ser menor ou igual a ${n}`),
        toHaveLength: (n) => check(actual != null && actual.length === n, `ter tamanho ${n}`),
        toHaveProperty: (path, ...v) => {
          const r = getPath(actual, path);
          if (v.length) check(r.found && deepEqual(r.value, v[0]), `ter ${path} = ${fmt(v[0])}`);
          else check(r.found, `ter a propriedade ${path}`);
        },
        toBeType: (t) => check(typeOf(actual) === t, `ser do tipo ${t}`),
      };
    };
    const m = make(false);
    m.not = make(true);
    return m;
  }

  function test(name, fn) {
    const prev = inTest;
    inTest = true;
    try {
      fn();
      out.tests.push({ name: String(name), passed: true, error: null });
    } catch (e) {
      out.tests.push({ name: String(name), passed: false, error: e && e.message ? e.message : String(e) });
    } finally {
      inTest = prev;
    }
  }
  test.skip = (name) => out.logs.push(`teste pulado: ${name}`);

  // ---------- console ----------
  const log = (level) => (...args) => {
    out.logs.push((level ? level + ": " : "") + args.map(str).join(" "));
  };
  const console = { log: log(""), info: log(""), debug: log(""), warn: log("aviso"), error: log("erro") };

  // ---------- env e vars ----------
  const store = (data, changes) => ({
    get: (k) => data[k],
    set: (k, v) => {
      const s = v === undefined || v === null ? "" : typeof v === "string" ? v : JSON.stringify(v);
      data[k] = s;
      changes[k] = s;
    },
    unset: (k) => {
      delete data[k];
      changes[k] = null;
    },
    has: (k) => Object.prototype.hasOwnProperty.call(data, k),
    all: () => Object.assign({}, data),
    toObject: () => Object.assign({}, data),
  });
  const env = store(envData, out.env);
  const vars = store(varsData, out.vars);

  const uuid4 = () => {
    const b = new Uint8Array(16);
    G.crypto.getRandomValues(b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    const h = Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");
    return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`;
  };
  const dynamic = {
    $guid: uuid4,
    $randomUUID: uuid4,
    $timestamp: () => String(Math.floor(Date.now() / 1000)),
    $isoTimestamp: () => new Date().toISOString(),
    $randomInt: () => String(Math.floor(Math.random() * 1001)),
  };
  const lookup = (k) =>
    k in varsData ? varsData[k] : k in envData ? envData[k] : k in dynamic ? dynamic[k]() : undefined;
  const replaceIn = (s) =>
    String(s).replace(/\{\{\s*([^}]+?)\s*\}\}/g, (m, k) => {
      const v = lookup(k);
      return v === undefined ? m : v;
    });

  // ---------- req ----------
  const r = input.request;
  const req = {
    method: r.method,
    url: r.url,
    headers: Object.assign({}, r.headers || {}),
    body: r.body,
    setHeader(k, v) {
      const existing = findKey(this.headers, k);
      if (existing) delete this.headers[existing];
      this.headers[k] = String(v);
    },
    getHeader(k) {
      const key = findKey(this.headers, k);
      return key === undefined ? undefined : this.headers[key];
    },
    removeHeader(k) {
      for (const h of Object.keys(this.headers)) if (h.toLowerCase() === String(k).toLowerCase()) delete this.headers[h];
    },
  };

  // ---------- res ----------
  let res;
  if (input.response) {
    const x = input.response;
    const hdrs = {};
    for (const h of x.headers) hdrs[h.name.toLowerCase()] = h.value;
    let parsed;
    res = {
      status: x.status,
      statusText: x.status_text,
      headers: hdrs,
      body: x.body,
      time: x.elapsed_ms,
      size: x.size,
      text: () => x.body,
      json: () => {
        if (parsed === undefined) parsed = JSON.parse(x.body);
        return parsed;
      },
      header: (n) => hdrs[String(n).toLowerCase()],
    };
  }

  // ---------- pm.* (compatibilidade com Postman) ----------
  const chai = (actual, negate = false) => {
    const self = {};
    const check = (cond, what) => {
      assert(negate ? !cond : !!cond, `esperado ${fmt(actual)} ${negate ? "não " : ""}${what}`);
      return self;
    };
    const chain = ["to", "be", "been", "is", "that", "which", "and", "has", "have", "with", "at", "of", "same", "deep", "own", "any", "all"];
    for (const c of chain) Object.defineProperty(self, c, { get: () => self });
    Object.defineProperty(self, "not", { get: () => chai(actual, !negate) });
    Object.defineProperty(self, "ok", { get: () => check(!!actual, "ser verdadeiro") });
    Object.defineProperty(self, "true", { get: () => check(actual === true, "ser true") });
    Object.defineProperty(self, "false", { get: () => check(actual === false, "ser false") });
    Object.defineProperty(self, "null", { get: () => check(actual === null, "ser null") });
    Object.defineProperty(self, "undefined", { get: () => check(actual === undefined, "ser undefined") });
    Object.defineProperty(self, "empty", {
      get: () => check(actual != null && (actual.length === 0 || (typeof actual === "object" && Object.keys(actual).length === 0)), "ser vazio"),
    });
    Object.defineProperty(self, "exist", { get: () => check(actual !== null && actual !== undefined, "existir") });
    self.equal = self.equals = self.eq = (e) => check(actual === e, `ser ${fmt(e)}`);
    self.eql = (e) => check(deepEqual(actual, e), `igual a ${fmt(e)}`);
    self.include = self.includes = self.contain = self.contains = (e) => check(contains(actual, e), `conter ${fmt(e)}`);
    self.property = (p, ...v) => {
      const r = getPath(actual, [p]);
      if (v.length) check(r.found && deepEqual(r.value, v[0]), `ter ${p} = ${fmt(v[0])}`);
      else check(r.found, `ter a propriedade ${p}`);
      return chai(r.value, false);
    };
    self.above = self.greaterThan = self.gt = (n) => check(actual > n, `ser maior que ${n}`);
    self.below = self.lessThan = self.lt = (n) => check(actual < n, `ser menor que ${n}`);
    self.least = self.gte = (n) => check(actual >= n, `ser maior ou igual a ${n}`);
    self.most = self.lte = (n) => check(actual <= n, `ser menor ou igual a ${n}`);
    self.a = self.an = (t) => check(typeOf(actual) === String(t).toLowerCase(), `ser do tipo ${t}`);
    self.lengthOf = self.length = (n) => check(actual != null && actual.length === n, `ter tamanho ${n}`);
    self.match = (re) => check(re.test(String(actual)), `casar com ${re}`);
    self.oneOf = (list) => check(list.some((x) => deepEqual(x, actual)), `ser um de ${fmt(list)}`);
    // pm.response.to.have.status(200)
    self.status = (code) => {
      const s = actual && actual.code !== undefined ? actual.code : actual;
      const ok = typeof code === "number" ? s === code : actual && actual.status === code;
      assert(negate ? !ok : ok, `esperado status ${fmt(code)}, veio ${fmt(s)}`);
    };
    self.header = (name, value) => {
      const h = actual && actual.headers ? actual.headers.get(name) : undefined;
      const ok = value === undefined ? h !== undefined : h === value;
      assert(negate ? !ok : ok, `esperado header ${name}${value === undefined ? "" : " = " + fmt(value)}`);
    };
    self.jsonBody = () => {
      let ok = true;
      try { actual.json(); } catch (e) { ok = false; }
      assert(negate ? !ok : ok, "esperado corpo JSON");
    };
    return self;
  };

  const pmScope = (data, changes) => {
    const s = store(data, changes);
    return {
      get: s.get, set: s.set, unset: s.unset, has: s.has, toObject: s.toObject,
      clear: () => Object.keys(data).forEach(s.unset),
      replaceIn,
    };
  };
  // HeaderList do Postman sobre um objeto { nome: valor }.
  const headerList = (obj, set, remove) => ({
    get: (n) => {
      const k = findKey(obj, n);
      return k === undefined ? undefined : obj[k];
    },
    has: (n) => findKey(obj, n) !== undefined,
    add: (h) => set(h.key, h.value),
    upsert: (h) => set(h.key, h.value),
    remove: (n) => remove(n),
    all: () => Object.keys(obj).map((k) => ({ key: k, value: obj[k] })),
    each: (fn) => Object.keys(obj).forEach((k) => fn({ key: k, value: obj[k] })),
    count: () => Object.keys(obj).length,
    toObject: () => Object.assign({}, obj),
  });
  const reqHeaders = () =>
    headerList(req.headers, (k, v) => req.setHeader(k, v), (n) => req.removeHeader(n));

  // pm.request.url: o essencial do Url do Postman, lendo e escrevendo req.url.
  const splitUrl = () => {
    let s = String(req.url), hash = "", query = "", protocol = "";
    const hi = s.indexOf("#");
    if (hi >= 0) { hash = s.slice(hi + 1); s = s.slice(0, hi); }
    const qi = s.indexOf("?");
    if (qi >= 0) { query = s.slice(qi + 1); s = s.slice(0, qi); }
    const pi = s.indexOf("://");
    if (pi >= 0) { protocol = s.slice(0, pi); s = s.slice(pi + 3); }
    const si = s.indexOf("/");
    const hostport = si >= 0 ? s.slice(0, si) : s;
    const path = si >= 0 ? s.slice(si) : "";
    const m = hostport.match(/^(.*):(\d+)$/);
    return { protocol, host: m ? m[1] : hostport, port: m ? m[2] : "", path, query, hash };
  };
  const joinUrl = (p) =>
    (p.protocol ? p.protocol + "://" : "") + p.host + (p.port ? ":" + p.port : "") + p.path +
    (p.query ? "?" + p.query : "") + (p.hash ? "#" + p.hash : "");
  const queryPairs = () =>
    splitUrl().query.split("&").filter(Boolean).map((p) => {
      const i = p.indexOf("=");
      return i < 0 ? { key: dec(p), value: null } : { key: dec(p.slice(0, i)), value: dec(p.slice(i + 1)) };
    });
  const setQuery = (list) => {
    const p = splitUrl();
    p.query = list
      .map((q) => encodeURIComponent(q.key) + (q.value === null || q.value === undefined ? "" : "=" + encodeURIComponent(q.value)))
      .join("&");
    req.url = joinUrl(p);
  };
  const urlObject = () => {
    const u = {
      toString: () => String(req.url),
      getRaw: () => String(req.url),
      getPath: () => splitUrl().path || "/",
      getPathWithQuery: () => {
        const p = splitUrl();
        return (p.path || "/") + (p.query ? "?" + p.query : "");
      },
      getQueryString: () => splitUrl().query,
      getHost: () => splitUrl().host,
      getRemote: () => {
        const p = splitUrl();
        return p.host + (p.port ? ":" + p.port : "");
      },
      update: (v) => { req.url = String(v); },
      query: {
        all: () => queryPairs(),
        get: (k) => { const q = queryPairs().find((x) => x.key === k); return q ? q.value : undefined; },
        has: (k) => queryPairs().some((x) => x.key === k),
        toObject: () => Object.fromEntries(queryPairs().map((q) => [q.key, q.value])),
        each: (fn) => queryPairs().forEach(fn),
        count: () => queryPairs().length,
        add: (q) => setQuery(queryPairs().concat([q])),
        upsert: (q) => {
          const list = queryPairs();
          const i = list.findIndex((x) => x.key === q.key);
          if (i >= 0) list[i] = q; else list.push(q);
          setQuery(list);
        },
        remove: (k) => setQuery(queryPairs().filter((x) => x.key !== (typeof k === "object" ? k.key : k))),
        toString: () => splitUrl().query,
      },
    };
    Object.defineProperty(u, "raw", { get: () => String(req.url) });
    Object.defineProperty(u, "protocol", { get: () => splitUrl().protocol });
    Object.defineProperty(u, "host", { get: () => splitUrl().host.split(".") });
    Object.defineProperty(u, "port", { get: () => splitUrl().port });
    Object.defineProperty(u, "path", { get: () => splitUrl().path.split("/").filter(Boolean) });
    return u;
  };

  // Resposta no formato do Postman (pm.response e o res de pm.sendRequest).
  const makeResponse = (x) => {
    const obj = {};
    for (const [k, v] of x.headers) {
      const old = findKey(obj, k);
      obj[old === undefined ? k : old] = v;
    }
    let parsed;
    const resp = {
      code: x.code,
      status: x.status,
      responseTime: x.time,
      responseSize: x.size,
      headers: headerList(obj, () => {}, () => {}),
      cookies: { get: () => undefined, has: () => false, toObject: () => ({}), all: () => [] },
      json: () => {
        if (parsed === undefined) parsed = JSON.parse(x.body);
        return parsed;
      },
      text: () => x.body,
      reason: () => x.status,
      stream: x.body,
    };
    Object.defineProperty(resp, "to", { get: () => chai(resp) });
    return resp;
  };

  // ---------- pm.sendRequest ----------
  const pending = [];
  let current = null;
  const toHeaderPairs = (h) => {
    if (!h) return [];
    if (typeof h === "string") {
      return h.split(/\r?\n/).map((l) => l.trim()).filter(Boolean).map((l) => {
        const i = l.indexOf(":");
        return [l.slice(0, i).trim(), l.slice(i + 1).trim()];
      });
    }
    if (Array.isArray(h)) return h.filter((x) => x && !x.disabled).map((x) => [String(x.key), String(x.value)]);
    if (typeof h.toObject === "function") h = h.toObject();
    return Object.keys(h).map((k) => [k, String(h[k])]);
  };
  const urlFromObject = (u) => {
    if (typeof u === "string") return u;
    if (!u) return "";
    if (u.raw) return u.raw;
    if (typeof u.toString === "function" && u.toString !== Object.prototype.toString) return u.toString();
    const host = Array.isArray(u.host) ? u.host.join(".") : u.host || "";
    const path = Array.isArray(u.path) ? "/" + u.path.join("/") : u.path || "";
    const q = (u.query || []).filter((x) => !x.disabled).map((x) => x.key + "=" + (x.value || "")).join("&");
    return (u.protocol ? u.protocol + "://" : "") + host + (u.port ? ":" + u.port : "") + path + (q ? "?" + q : "");
  };
  const normalizeCall = (spec) => {
    if (typeof spec === "string") return { method: "GET", url: replaceIn(spec), headers: [], body: null, form: null };
    const headers = toHeaderPairs(spec.header || spec.headers);
    const hasHeader = (n) => headers.some(([k]) => k.toLowerCase() === n);
    const call = {
      method: String(spec.method || "GET").toUpperCase(),
      url: replaceIn(urlFromObject(spec.url)),
      headers,
      body: null,
      form: null,
    };
    const b = spec.body;
    if (typeof b === "string") call.body = b;
    else if (b && b.mode === "urlencoded") {
      const list = Array.isArray(b.urlencoded) ? b.urlencoded.filter((x) => !x.disabled) : Object.entries(b.urlencoded || {}).map(([key, value]) => ({ key, value }));
      call.body = list.map((x) => encodeURIComponent(x.key) + "=" + encodeURIComponent(x.value === undefined ? "" : x.value)).join("&");
      if (!hasHeader("content-type")) headers.push(["Content-Type", "application/x-www-form-urlencoded"]);
    } else if (b && b.mode === "formdata") {
      call.form = (b.formdata || []).filter((x) => !x.disabled && x.type !== "file").map((x) => [String(x.key), String(x.value === undefined ? "" : x.value)]);
    } else if (b && b.mode === "graphql") {
      const g = b.graphql || {};
      let variables = g.variables;
      if (typeof variables === "string") { try { variables = JSON.parse(variables || "{}"); } catch (e) { variables = {}; } }
      call.body = JSON.stringify({ query: g.query, variables });
      if (!hasHeader("content-type")) headers.push(["Content-Type", "application/json"]);
    } else if (b && b.raw !== undefined) {
      call.body = typeof b.raw === "string" ? b.raw : JSON.stringify(b.raw);
    }
    if (call.body !== null) call.body = replaceIn(call.body);
    for (const h of headers) h[1] = replaceIn(h[1]);
    return call;
  };
  const sendRequest = (spec, cb) => {
    let resolve, reject;
    const p = new Promise((a, b) => { resolve = a; reject = b; });
    pending.push({ call: normalizeCall(spec), cb, resolve, reject });
    if (typeof cb === "function") p.catch(() => {});
    return p;
  };
  G.__next = () => {
    current = pending.shift() || null;
    return current ? JSON.stringify(current.call) : null;
  };
  G.__deliver = (text) => {
    const item = current;
    current = null;
    if (!item) return null;
    const reply = JSON.parse(text);
    const err = reply.error !== undefined ? new Error(reply.error) : null;
    const resp = err ? null : makeResponse(reply);
    if (typeof item.cb === "function") {
      try {
        item.cb(err, resp);
      } catch (e) {
        setError(e);
      }
    }
    if (err) item.reject(err); else item.resolve(resp);
    return null;
  };

  // ---------- require e bibliotecas ----------
  const libCache = {};
  const lib = (name) => {
    if (name in libCache) return libCache[name];
    const f = G.__libs[name];
    if (!f) throw new Error(`biblioteca "${name}" não carregada`);
    const module = { exports: {} };
    // Antes de rodar: a lodash lê o próprio global `_` ao carregar.
    libCache[name] = module.exports;
    f.call(G, module, module.exports, require);
    libCache[name] = module.exports;
    return module.exports;
  };
  const uuidModule = {
    v4: uuid4,
    NIL: "00000000-0000-0000-0000-000000000000",
    validate: (s) => /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(String(s)),
  };
  const builtins = {
    "crypto-js": () => lib("crypto-js"),
    lodash: () => lib("lodash"),
    moment: () => lib("moment"),
    uuid: () => uuidModule,
    atob: () => atob,
    btoa: () => btoa,
    chai: () => ({ expect: (v) => chai(v) }),
  };
  const bareName = (n) => String(n).replace(/^(npm|jsr):/, "").replace(/(.)@[^@/]*$/, "$1");
  function require(n) {
    const k = bareName(n);
    if (Object.prototype.hasOwnProperty.call(builtins, k)) return builtins[k]();
    throw new Error(`require("${n}"): módulo não disponível no Raven (há ${Object.keys(builtins).join(", ")})`);
  }

  // pm.require: pacote da biblioteca do Postman (packages/<nome>.js), como CommonJS.
  const modules = {};
  const pmRequire = (n) => {
    const raw = String(n);
    if (/^(npm|jsr):/.test(raw)) return require(raw);
    const name = raw.replace(/^@[^/]+\//, "");
    if (Object.prototype.hasOwnProperty.call(modules, name)) return modules[name].exports;
    if (!Object.prototype.hasOwnProperty.call(packages, name)) {
      throw new Error(`pacote "${raw}" não encontrado: coloque o código em packages/${name}.js no workspace`);
    }
    const module = { exports: {} };
    modules[name] = module;
    new Function("module", "exports", "require", packages[name])(module, module.exports, require);
    return module.exports;
  };

  // ---------- pm ----------
  const pm = {
    environment: Object.assign(pmScope(envData, out.env), { name: input.envName || "" }),
    collectionVariables: pmScope(varsData, out.vars),
    globals: pmScope(varsData, out.vars),
    variables: {
      get: (k) => (k in varsData ? varsData[k] : envData[k]),
      set: (k, v) => vars.set(k, v),
      unset: (k) => vars.unset(k),
      has: (k) => k in varsData || k in envData,
      toObject: () => Object.assign({}, envData, varsData),
      replaceIn,
    },
    request: {
      get method() { return req.method; },
      set method(v) { req.method = v; },
      get url() { return urlObject(); },
      set url(v) { req.url = String(v); },
      get headers() { return reqHeaders(); },
      get body() {
        return {
          mode: "raw",
          raw: req.body,
          toString: () => req.body || "",
          update: (v) => { req.body = typeof v === "string" ? v : v && v.raw !== undefined ? String(v.raw) : JSON.stringify(v); },
        };
      },
      set body(v) { req.body = typeof v === "string" ? v : v && v.raw !== undefined ? String(v.raw) : JSON.stringify(v); },
      addHeader: (h) => req.setHeader(h.key, h.value),
      upsertHeader: (h) => req.setHeader(h.key, h.value),
      removeHeader: (n) => req.removeHeader(typeof n === "object" ? n.key : n),
      toJSON: () => ({ method: req.method, url: req.url, header: reqHeaders().all(), body: { mode: "raw", raw: req.body } }),
    },
    test,
    expect: (v) => chai(v),
    info: { requestName: input.requestName || "", eventName: input.phase === "pre" ? "prerequest" : "test", iteration: 0, iterationCount: 1 },
    sendRequest,
    require: pmRequire,
    execution: {
      location: Object.assign([input.requestName || ""], { current: input.requestName || "" }),
      skipRequest: () => {
        if (input.phase === "pre") out.skip = true;
        else console.warn("pm.execution.skipRequest() só vale no pré-script");
      },
      setNextRequest: () => console.warn("pm.execution.setNextRequest() não é suportado no Raven"),
    },
  };
  pm.test.skip = test.skip;
  if (res) {
    pm.response = makeResponse({
      code: res.status,
      status: res.statusText,
      time: res.time,
      size: res.size,
      headers: input.response.headers.map((h) => [h.name, h.value]),
      body: res.body,
    });
  }

  const btoa = (s) => {
    const chars = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let o = "";
    const bytes = unescape(encodeURIComponent(String(s)));
    for (let i = 0; i < bytes.length; i += 3) {
      const a = bytes.charCodeAt(i), b = bytes.charCodeAt(i + 1), c = bytes.charCodeAt(i + 2);
      o += chars[a >> 2] + chars[((a & 3) << 4) | (b >> 4)] +
        (isNaN(b) ? "=" : chars[((b & 15) << 2) | (c >> 6)]) + (isNaN(c) ? "=" : chars[c & 63]);
    }
    return o;
  };
  const atob = (s) => {
    const chars = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bits = 0, n = 0, o = "";
    for (const ch of String(s).replace(/=+$/, "")) {
      const v = chars.indexOf(ch);
      if (v < 0) continue;
      bits = (bits << 6) | v;
      n += 6;
      if (n >= 8) { n -= 8; o += String.fromCharCode((bits >> n) & 255); }
    }
    try {
      return decodeURIComponent(escape(o));
    } catch (e) {
      return o;
    }
  };

  // xml2Json do Postman: atributos em "$", texto misto em "_", filhos repetidos viram lista.
  const xml2Json = (xml) => {
    const s = String(xml);
    let i = 0;
    const entity = (t) =>
      t.replace(/&(#x[0-9a-f]+|#\d+|lt|gt|amp|quot|apos);/gi, (m, e) => {
        const k = e.toLowerCase();
        if (k[0] === "#") return String.fromCodePoint(k[1] === "x" ? parseInt(k.slice(2), 16) : parseInt(k.slice(1), 10));
        return { lt: "<", gt: ">", amp: "&", quot: '"', apos: "'" }[k];
      });
    const skipMisc = () => {
      for (;;) {
        while (i < s.length && /\s/.test(s[i])) i++;
        if (s.startsWith("<?", i)) i = s.indexOf("?>", i) + 2;
        else if (s.startsWith("<!--", i)) i = s.indexOf("-->", i) + 3;
        else if (s.startsWith("<!DOCTYPE", i) || s.startsWith("<!doctype", i)) i = s.indexOf(">", i) + 1;
        else return;
        if (i <= 1) throw new Error("xml2Json: XML inválido");
      }
    };
    const element = () => {
      if (s[i] !== "<") throw new Error("xml2Json: XML inválido");
      i++;
      const name = s.slice(i).match(/^[^\s/>]+/)[0];
      i += name.length;
      const attrs = {};
      for (;;) {
        while (/\s/.test(s[i])) i++;
        if (s[i] === "/" || s[i] === ">") break;
        const m = s.slice(i).match(/^([^\s=/>]+)\s*=\s*("([^"]*)"|'([^']*)')/);
        if (!m) throw new Error("xml2Json: atributo inválido");
        attrs[m[1]] = entity(m[3] !== undefined ? m[3] : m[4]);
        i += m[0].length;
      }
      const node = {};
      let text = "", hasChild = false;
      if (s[i] === "/") i += 2;
      else {
        i++;
        for (;;) {
          if (i >= s.length) throw new Error(`xml2Json: <${name}> sem fechamento`);
          if (s.startsWith("</", i)) {
            i = s.indexOf(">", i) + 1;
            break;
          }
          if (s.startsWith("<![CDATA[", i)) {
            const e = s.indexOf("]]>", i);
            text += s.slice(i + 9, e);
            i = e + 3;
          } else if (s.startsWith("<!--", i)) i = s.indexOf("-->", i) + 3;
          else if (s.startsWith("<?", i)) i = s.indexOf("?>", i) + 2;
          else if (s[i] === "<") {
            const [k, v] = element();
            hasChild = true;
            if (k in node) node[k] = [].concat(node[k], [v]);
            else node[k] = v;
          } else {
            const e = s.indexOf("<", i);
            text += entity(s.slice(i, e < 0 ? s.length : e));
            i = e < 0 ? s.length : e;
          }
        }
      }
      text = text.trim();
      const hasAttrs = Object.keys(attrs).length > 0;
      if (!hasChild && !hasAttrs) return [name, text];
      if (hasAttrs) node.$ = attrs;
      if (text) node._ = text;
      return [name, node];
    };
    skipMisc();
    const [k, v] = element();
    return { [k]: v };
  };

  // ---------- globais (os scripts podem redeclarar com let/const) ----------
  if (!G.crypto) {
    G.crypto = {
      getRandomValues: (a) => {
        for (let k = 0; k < a.length; k++) a[k] = Math.floor(Math.random() * 256);
        return a;
      },
      randomUUID: uuid4,
    };
  }
  const tests = {};
  const legacyEnv = (k) => (k in envData ? envData[k] : undefined);
  const postman = {
    setEnvironmentVariable: (k, v) => env.set(k, v),
    getEnvironmentVariable: legacyEnv,
    clearEnvironmentVariable: (k) => env.unset(k),
    clearEnvironmentVariables: () => Object.keys(envData).forEach(env.unset),
    setGlobalVariable: (k, v) => vars.set(k, v),
    getGlobalVariable: (k) => varsData[k],
    clearGlobalVariable: (k) => vars.unset(k),
    clearGlobalVariables: () => Object.keys(varsData).forEach(vars.unset),
    getResponseHeader: (n) => (res ? res.header(n) : undefined),
    getResponseCookie: () => undefined,
    setNextRequest: () => console.warn("postman.setNextRequest() não é suportado no Raven"),
  };
  const legacy = {
    req, res, env, vars, expect, test, console, pm, btoa, atob, require, postman, tests, xml2Json,
    environment: Object.assign({}, envData),
    globals: Object.assign({}, varsData),
    data: {},
    iteration: 0,
    request: {
      url: req.url,
      method: req.method,
      headers: Object.assign({}, req.headers),
      data: req.body === null || req.body === undefined ? {} : req.body,
      name: input.requestName || "",
    },
  };
  if (res) {
    Object.assign(legacy, {
      responseBody: res.body,
      responseCode: { code: res.status, name: res.statusText, detail: res.statusText },
      responseHeaders: pm.response.headers.toObject(),
      responseTime: res.time,
      responseCookies: [],
    });
  }
  for (const k of Object.keys(legacy)) {
    Object.defineProperty(G, k, { value: legacy[k], writable: true, configurable: true });
  }
  const lazyGlobal = (k, name) =>
    Object.defineProperty(G, k, {
      configurable: true,
      get: () => (G.__libs[name] ? lib(name) : undefined),
      set: (v) => Object.defineProperty(G, k, { value: v, writable: true, configurable: true }),
    });
  lazyGlobal("CryptoJS", "crypto-js");
  lazyGlobal("_", "lodash");
  lazyGlobal("moment", "moment");

  G.__finish = () => {
    // Sintaxe antiga: tests["nome"] = condição.
    for (const k of Object.keys(tests)) {
      const ok = !!tests[k];
      out.tests.push({ name: k, passed: ok, error: ok ? null : "falhou" });
    }
    out.request = { method: String(req.method), url: String(req.url), headers: req.headers, body: req.body === undefined ? null : req.body };
    return JSON.stringify(out);
  };

  // ---------- o script ----------
  let fn = null, isAsync = false;
  try {
    fn = new Function(code);
  } catch (e) {
    if (e instanceof SyntaxError && /\bawait\b/.test(code)) {
      try {
        const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor;
        fn = new AsyncFunction(code);
        isAsync = true;
      } catch (e2) {
        setError(e2);
      }
    } else {
      setError(e);
    }
  }
  if (fn) {
    try {
      const r = fn();
      if (isAsync && r) r.catch(setError);
    } catch (e) {
      setError(e);
    }
  }
}
