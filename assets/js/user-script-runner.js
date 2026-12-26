// Trình chạy script người dùng cho tiện ích như Tampermonkey. Chạy trong thế giới riêng của tiện ích.
// WebView2 không cung cấp chrome.userScripts, và trong thế giới này `eval` cùng <script> nội tuyến bị từ chối.
// Văn bản script được giao cho Aura, nơi chạy nó trực tiếp qua máy web trong cùng khung.
(() => {
  if (globalThis.__auraSkrip) return;
  const NAME = 'auraJalan';
  let sent = 0, acked = 0, held = [];
  const cb = new Map();
  const RAW = EventTarget.prototype.dispatchEvent;
  const done = (id, err) => {
    if (!cb.has(id)) return;
    const f = cb.get(id);
    cb.delete(id);
    if (err) console.error('Aura:', err);
    // Hoàn tất theo thứ tự: mục phía trước có thể chưa được thông báo.
    while (acked < sent && !cb.has(acked + 1)) acked++;
    f?.(err);
    // Thông điệp được thả có thể kích hoạt script mới; phần còn lại chờ script đó, như thứ tự gốc.
    while (held.length && acked >= sent) {
      const h = held.shift();
      Reflect.apply(RAW, h.on, [h.e]);
    }
  };
  // Yêu cầu Aura cài hàm của nó vào trang này. Yêu cầu bị chặn và không bao giờ rời khỏi máy tính.
  const call = () => typeof globalThis[NAME] === 'function' || void fetch('https://aura.invalid/siap', { mode: 'no-cors', credentials: 'omit' }).catch(() => {});
  const run = (main, code, f) => {
    const id = ++sent;
    cb.set(id, f);
    const go = t => {
      if (typeof globalThis[NAME] === 'function') globalThis[NAME](JSON.stringify({ id, main, code: main ? wrap(String(code)) : String(code) }));
      else if (t < 150) {
        if (t % 15 === 14) call();
        return setTimeout(go, t < 50 ? 4 : 40, t + 1);
      }
      else return done(id, 'skrip tidak bisa dijalankan di bingkai ini');
      setTimeout(done, 15000, id);
    };
    go(0);
  };

  const slots = {};
  Object.defineProperty(globalThis, '__auraSkrip', { value: Object.freeze({ run, done, slots }) });
  call();

  // Trình quản lý script cài bộ nhận trên `window` rồi gỡ nó ngay sau đó, vì lần tiêm gốc là tức thì.
  // Bộ nhận được gửi gắm để script đến hơi muộn vẫn tới nơi.
  const aim = /^\s*window\["([^"\\]+)"\]\s*=/;
  const keep = code => {
    const m = aim.exec(code), set = m && Object.getOwnPropertyDescriptor(globalThis, m[1])?.set;
    if (!set) return code;
    Object.defineProperty(slots, m[1], { configurable: true, set(v) { delete slots[m[1]]; Reflect.apply(set, globalThis, [v]); } });
    return `__auraSkrip.slots["${m[1]}"] =` + code.slice(m[0].length);
  };
  // Chạy trên trang: `defineProperty` chỉ bị thay trong lúc `go`, rồi lập tức được khôi phục.
  const host = (go, tag) => {
    const w = window, O = Object, real = O.defineProperty;
    const mine = function defineProperty(o, k, d) {
      if (o === w && typeof k === 'string' && d.set && !d.get && d.configurable) {
        real(w, tag + k, { __proto__: null, configurable: true, set(v) { delete w[tag + k]; d.set(v); } });
      }
      return real(o, k, d);
    };
    O.defineProperty = mine;
    try { go.call(w); } finally { if (O.defineProperty === mine) O.defineProperty = real; }
  };
  const tag = '_' + Math.random().toString(36).slice(2);
  const wrap = code => {
    const m = aim.exec(code);
    if (m) code = `window["${tag + m[1]}" in window ? "${tag + m[1]}" : "${m[1]}"] =` + code.slice(m[0].length);
    return `function(){(${host})(function(){${code}\n},"${tag}")}`;
  };

  // Kết quả `eval` quả thực không quay lại, nhưng trình quản lý script chỉ dùng hiệu ứng của nó.
  try { globalThis.eval = code => (typeof code === 'string' ? run(false, keep(code)) : code); } catch {}

  const add = Node.prototype.appendChild;
  Node.prototype.appendChild = function (x) {
    const code = x instanceof HTMLScriptElement && !x.src && /^$|javascript|module/.test(x.type) ? x.textContent : '';
    if (!code) return Reflect.apply(add, this, [x]);
    run(true, code);
    return x;
  };
  // Thông điệp tới trang bị giữ đến khi script gửi trước đã chạy và sẵn sàng nghe.
  EventTarget.prototype.dispatchEvent = function (e) {
    if (acked >= sent) return Reflect.apply(RAW, this, [e]);
    held.push({ on: this, e });
    return true;
  };
  // Khung trống chỉ dùng để lấy hàm gốc; tại đây không điền script được.
  const doc = Object.getOwnPropertyDescriptor(HTMLIFrameElement.prototype, 'contentDocument');
  Object.defineProperty(HTMLIFrameElement.prototype, 'contentDocument', {
    ...doc,
    get() { return /^javascript:/i.test(this.getAttribute('src') || '') ? null : Reflect.apply(doc.get, this, []); },
  });
})();
