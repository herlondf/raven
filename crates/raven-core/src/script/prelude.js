// API dos scripts do Raven. Roda dentro do QuickJS, sem disco e sem rede.
// Entrada: __input (objeto). Saída: JSON devolvido por __run().
"use strict";

function __run(input, code) {
  const out = { request: null, env: {}, vars: {}, tests: [], logs: [], error: null };
  const envData = Object.assign({}, input.env || {});
  const varsData = Object.assign({}, input.vars || {});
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

  // ---------- req ----------
  const r = input.request;
  const req = {
    method: r.method,
    url: r.url,
    headers: Object.assign({}, r.headers || {}),
    body: r.body,
    setHeader(k, v) {
      const existing = Object.keys(this.headers).find((h) => h.toLowerCase() === String(k).toLowerCase());
      if (existing) delete this.headers[existing];
      this.headers[k] = String(v);
    },
    getHeader(k) {
      const key = Object.keys(this.headers).find((h) => h.toLowerCase() === String(k).toLowerCase());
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
    return { get: s.get, set: s.set, unset: s.unset, has: s.has, toObject: s.toObject, clear: () => Object.keys(data).forEach(s.unset) };
  };
  const headerList = (obj) => ({
    get: (n) => req.getHeader.call({ headers: obj }, n),
    has: (n) => req.getHeader.call({ headers: obj }, n) !== undefined,
    add: (h) => req.setHeader(h.key, h.value),
    upsert: (h) => req.setHeader(h.key, h.value),
    remove: (n) => req.removeHeader(n),
    toObject: () => Object.assign({}, obj),
  });
  const pm = {
    environment: Object.assign(pmScope(envData, out.env), { name: input.envName || "" }),
    collectionVariables: pmScope(varsData, out.vars),
    globals: pmScope(varsData, out.vars),
    variables: {
      get: (k) => (k in varsData ? varsData[k] : envData[k]),
      set: (k, v) => vars.set(k, v),
      has: (k) => k in varsData || k in envData,
      replaceIn: (s) => String(s).replace(/\{\{\s*([^}]+?)\s*\}\}/g, (m, k) => (k in varsData ? varsData[k] : k in envData ? envData[k] : m)),
    },
    request: {
      get method() { return req.method; },
      set method(v) { req.method = v; },
      get url() { return { toString: () => req.url, raw: req.url }; },
      set url(v) { req.url = String(v); },
      get headers() { return headerList(req.headers); },
      get body() { return { raw: req.body, mode: "raw", toString: () => req.body || "" }; },
    },
    test,
    expect: (v) => chai(v),
    info: { requestName: input.requestName || "", eventName: input.phase === "pre" ? "prerequest" : "test" },
    sendRequest: () => { throw new Error("pm.sendRequest não é suportado no Raven"); },
  };
  if (res) {
    const pmHeaders = { get: (n) => res.header(n), has: (n) => res.header(n) !== undefined, toObject: () => Object.assign({}, res.headers) };
    pm.response = {
      code: res.status,
      status: res.statusText,
      responseTime: res.time,
      responseSize: res.size,
      headers: pmHeaders,
      json: res.json,
      text: res.text,
    };
    Object.defineProperty(pm.response, "to", { get: () => chai(pm.response) });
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
    return decodeURIComponent(escape(o));
  };

  try {
    const fn = new Function("req", "res", "env", "vars", "expect", "test", "console", "pm", "btoa", "atob", code);
    fn(req, res, env, vars, expect, test, console, pm, btoa, atob);
  } catch (e) {
    out.error = e && e.message ? (e.name && e.name !== "Error" ? e.name + ": " : "") + e.message : String(e);
  }
  out.request = { method: String(req.method), url: String(req.url), headers: req.headers, body: req.body === undefined ? null : req.body };
  return JSON.stringify(out);
}
