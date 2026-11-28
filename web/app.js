(function () {
  'use strict';

  var API = {
    status: '/api/status',
    fila: '/api/fila',
    imprimir: '/api/imprimir'
  };

  var POLL_MS = 3000;
  var TIMEOUT_MS = 6000;
  var THEME_KEY = 'rps-theme';

  var state = {
    serverOk: false,
    printer: 'UNKNOWN',
    printerMsg: '',
    sending: false,
    file: null,
    seen: false,
    queueSig: null,
    jobStatus: {}
  };

  function $(id) { return document.getElementById(id); }
  var el = {
    root: document.documentElement, metaTheme: $('metaTheme'), themeBtn: $('themeBtn'),
    connDot: $('connDot'), connText: $('connText'),
    alertBox: $('alertBox'), alertTitle: $('alertTitle'), alertText: $('alertText'),
    printerDot: $('printerDot'), printerStatus: $('printerStatus'), printerName: $('printerName'),
    serverAddr: $('serverAddr'), modeChip: $('modeChip'), printerMode: $('printerMode'),
    send: $('send'), form: $('sendForm'), fileInput: $('fileInput'),
    drop: $('drop'), pickBtn: $('pickBtn'), fileInfo: $('fileInfo'),
    fileName: $('fileName'), fileSize: $('fileSize'), swapBtn: $('swapBtn'), clearBtn: $('clearBtn'),
    progress: $('progress'), progressFill: $('progressFill'), progressText: $('progressText'),
    printBtn: $('printBtn'), printLabel: $('printLabel'), printSpin: $('printSpin'), feedback: $('feedback'),
    queueCount: $('queueCount'), queueEmpty: $('queueEmpty'), queueList: $('queueList'),
    emptyTitle: $('emptyTitle'), emptySub: $('emptySub')
  };

  /* ---------- Tema claro/escuro ---------- */

  var mq = window.matchMedia ? window.matchMedia('(prefers-color-scheme: dark)') : null;

  function systemTheme() { return mq && mq.matches ? 'dark' : 'light'; }

  function storedTheme() {
    try {
      var t = localStorage.getItem(THEME_KEY);
      return (t === 'light' || t === 'dark') ? t : null;
    } catch (e) { return null; }
  }

  function applyTheme(t) {
    el.root.setAttribute('data-theme', t);
    el.metaTheme.setAttribute('content', t === 'dark' ? '#17191C' : '#F4F5F6');
  }

  function toggleTheme() {
    var next = el.root.getAttribute('data-theme') === 'dark' ? 'light' : 'dark';
    el.root.classList.add('theme-anim');
    setTimeout(function () { el.root.classList.remove('theme-anim'); }, 350);
    try {
      // Escolha diferente do sistema fica salva e prevalece; igual ao sistema volta ao modo automático.
      if (next === systemTheme()) localStorage.removeItem(THEME_KEY);
      else localStorage.setItem(THEME_KEY, next);
    } catch (e) { /* sem armazenamento: vale só nesta sessão */ }
    applyTheme(next);
  }

  function onSystemThemeChange() {
    if (!storedTheme()) {
      el.root.classList.add('theme-anim');
      setTimeout(function () { el.root.classList.remove('theme-anim'); }, 350);
      applyTheme(systemTheme());
    }
  }

  if (mq) {
    if (mq.addEventListener) mq.addEventListener('change', onSystemThemeChange);
    else if (mq.addListener) mq.addListener(onSystemThemeChange);
  }
  el.themeBtn.addEventListener('click', toggleTheme);
  applyTheme(storedTheme() || systemTheme());

  /* ---------- Utilidades ---------- */

  function fetchJson(url) {
    var ctrl = typeof AbortController !== 'undefined' ? new AbortController() : null;
    var timer = setTimeout(function () { if (ctrl) ctrl.abort(); }, TIMEOUT_MS);
    return fetch(url, { cache: 'no-store', signal: ctrl ? ctrl.signal : undefined })
      .then(function (res) {
        return res.text().then(function (text) {
          var data;
          try { data = JSON.parse(text); } catch (e) { throw new Error('Resposta inválida do servidor.'); }
          if (!res.ok || !data || data.success !== true) {
            throw new Error((data && (data.message || data.error)) || 'Erro HTTP ' + res.status);
          }
          return data;
        });
      })
      .then(function (d) { clearTimeout(timer); return d; },
            function (e) { clearTimeout(timer); throw e; });
  }

  function fmtDate(iso) {
    if (!iso) return '—';
    var d = new Date(iso);
    if (isNaN(d.getTime())) return String(iso);
    return d.toLocaleString('pt-BR', { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit' });
  }

  function fmtSize(bytes) {
    if (bytes < 1024) return bytes + ' B';
    if (bytes < 1048576) return (bytes / 1024).toFixed(1).replace('.', ',') + ' KB';
    return (bytes / 1048576).toFixed(1).replace('.', ',') + ' MB';
  }

  function normPrinter(s) {
    s = String(s || '').toUpperCase();
    return (s === 'ONLINE' || s === 'OFFLINE') ? s : 'UNKNOWN';
  }

  function make(tag, cls, text) {
    var n = document.createElement(tag);
    if (cls) n.className = cls;
    if (text !== undefined && text !== null) n.textContent = text;
    return n;
  }

  function restart(node, cls) {
    node.classList.remove(cls);
    void node.offsetWidth;
    node.classList.add(cls);
  }

  /* ---------- Conexão, impressora e alerta ---------- */

  function setConnection(ok) {
    state.serverOk = ok;
    el.connDot.className = 'dot ' + (ok ? 'dot-online' : 'dot-offline');
    el.connText.textContent = ok ? 'Conectado' : 'Sem conexão';
  }

  function showAlert(title, text, warn) {
    el.alertTitle.textContent = title;
    el.alertText.textContent = text;
    el.alertBox.className = 'alert' + (warn ? ' is-warn' : '');
    el.alertBox.hidden = false;
  }

  function updateAlert() {
    if (!state.serverOk) {
      showAlert('Servidor indisponível.', 'Impressão desativada. Tentando reconectar…', true);
    } else if (state.printer === 'OFFLINE') {
      showAlert('Impressora offline.', 'O servidor não consegue falar com a impressora. O envio fica desativado até ela voltar.', false);
    } else if (state.printer !== 'ONLINE') {
      showAlert('Status da impressora indisponível.', state.printerMsg || 'Verifique a impressora e o spooler/CUPS no computador do servidor.', true);
    } else {
      el.alertBox.hidden = true;
    }
  }

  function renderPrinter(status, name, mock, msg) {
    var changed = state.seen && status !== state.printer;
    var cls = status.toLowerCase();
    state.printer = status;
    state.printerMsg = msg || '';
    el.printerDot.className = 'dot dot-lg dot-' + cls;
    el.printerStatus.textContent = status;
    el.printerStatus.className = 'st-word is-' + cls;
    el.printerName.textContent = name || '—';
    if (changed) restart(el.printerDot, 'pop');

    if (mock === true) { el.printerMode.textContent = 'MOCK'; el.modeChip.className = 'chip is-mock'; }
    else if (mock === false) { el.printerMode.textContent = 'REAL'; el.modeChip.className = 'chip'; }
    else { el.printerMode.textContent = '—'; el.modeChip.className = 'chip'; }
  }

  function updateSendState() {
    var blocked = !state.serverOk || state.printer !== 'ONLINE' || state.sending;
    el.pickBtn.disabled = blocked;
    el.swapBtn.disabled = blocked;
    el.clearBtn.disabled = blocked;
    el.fileInput.disabled = blocked;
    el.printBtn.disabled = blocked || !state.file;
    el.printBtn.setAttribute('aria-busy', state.sending ? 'true' : 'false');
  }

  function canInteract() {
    return state.serverOk && state.printer === 'ONLINE' && !state.sending;
  }

  /* ---------- Atualização periódica ---------- */

  function settle(promise, validate) {
    return promise.then(function (d) {
      if (!validate(d)) throw new Error('Resposta inválida do servidor.');
      return { ok: true, data: d };
    }).catch(function (e) { return { ok: false, error: e }; });
  }

  function refresh() {
    var pStatus = settle(fetchJson(API.status), function (d) { return d.server && d.printer; });
    var pFila = settle(fetchJson(API.fila), function (d) { return Array.isArray(d.queue); });

    return Promise.all([pStatus, pFila]).then(function (r) {
      var s = r[0], f = r[1];
      setConnection(s.ok || f.ok);

      if (s.ok) {
        var d = s.data;
        renderPrinter(normPrinter(d.printer.status), d.printer.name, typeof d.printer.mock === 'boolean' ? d.printer.mock : null, d.printer.message);
        var host = d.server.ip || d.server.host || '';
        el.serverAddr.textContent = host ? host + (d.server.port ? ':' + d.server.port : '') : '—';
        if (d.hotspot && d.hotspot.active && d.hotspot.ssid) {
          var wc = $('wifiChip');
          var ws = $('wifiSsid');
          if (wc && ws) {
            ws.textContent = d.hotspot.ssid;
            wc.hidden = false;
          }
        }
      } else if (f.ok) {
        renderPrinter(normPrinter(f.data.printer_status), el.printerName.textContent, null);
      } else {
        renderPrinter('UNKNOWN', 'Sem resposta do servidor', null);
      }

      if (f.ok) {
        el.queueList.classList.remove('stale');
        renderQueue(f.data.queue);
      } else if (state.queueSig === null) {
        showEmpty('Fila indisponível', 'Aguardando conexão com o servidor.');
      } else {
        el.queueList.classList.add('stale');
      }

      state.seen = true;
      updateAlert();
      updateSendState();
    });
  }

  var pollTimer = null;
  function pollLoop() {
    refresh().then(function () { pollTimer = setTimeout(pollLoop, POLL_MS); });
  }

  document.addEventListener('visibilitychange', function () {
    if (!document.hidden) { clearTimeout(pollTimer); pollLoop(); }
  });

  /* ---------- Fila ---------- */

  var JOB_LABELS = {
    QUEUED: ['Na fila', ''],
    PENDING: ['Na fila', ''],
    PRINTING: ['Imprimindo', 'is-active'],
    PROCESSING: ['Processando', 'is-active'],
    DONE: ['Concluído', 'is-ok'],
    COMPLETED: ['Concluído', 'is-ok'],
    SUCCESS: ['Concluído', 'is-ok'],
    FAILED: ['Falhou', 'is-err'],
    ERROR: ['Falhou', 'is-err'],
    CANCELLED: ['Cancelado', 'is-err'],
    UNKNOWN: ['Desconhecido', '']
  };

  function jobState(raw) {
    var info = JOB_LABELS[String(raw || '').toUpperCase()];
    return info ? { label: info[0], cls: info[1] } : { label: raw ? String(raw) : '—', cls: '' };
  }

  function showEmpty(title, sub) {
    el.emptyTitle.textContent = title;
    el.emptySub.textContent = sub;
    el.queueEmpty.hidden = false;
    el.queueList.hidden = true;
  }

  function renderQueue(queue) {
    var sig = JSON.stringify(queue.map(function (j) { return [j.id, j.filename, j.status, j.submitted_at]; }));
    if (sig === state.queueSig) return;
    var first = state.queueSig === null;
    state.queueSig = sig;

    el.queueCount.textContent = String(queue.length);
    el.queueList.textContent = '';

    if (!queue.length) {
      state.jobStatus = {};
      showEmpty('Fila vazia', 'Os trabalhos enviados aparecem aqui.');
      return;
    }

    el.queueEmpty.hidden = true;
    el.queueList.hidden = false;

    var nextStatus = {};
    queue.forEach(function (job) {
      var key = job.id !== undefined && job.id !== null ? String(job.id) : '';
      var li = make('li');
      var isNew = !first && key && !(key in state.jobStatus);
      if (isNew) li.className = 'enter';

      var main = make('div', 'job-main');
      main.appendChild(make('div', 'job-name', job.filename || '(sem nome)'));
      var meta = make('div', 'job-meta');
      if (key) {
        meta.appendChild(make('span', 'job-id', '#' + key));
        meta.appendChild(document.createTextNode(' · '));
      }
      meta.appendChild(document.createTextNode(fmtDate(job.submitted_at)));
      main.appendChild(meta);
      li.appendChild(main);

      var st = jobState(job.status);
      var pill = make('span', 'state ' + st.cls);
      if (st.cls === 'is-active') pill.appendChild(make('span', 'spin'));
      pill.appendChild(document.createTextNode(st.label));
      if (key && key in state.jobStatus && state.jobStatus[key] !== job.status) pill.classList.add('flash');
      li.appendChild(pill);

      if (key) nextStatus[key] = job.status;
      el.queueList.appendChild(li);
    });
    state.jobStatus = nextStatus;
  }

  /* ---------- Seleção de arquivo ---------- */

  function setFile(file) {
    state.file = file || null;
    if (file) {
      el.fileName.textContent = file.name;
      el.fileSize.textContent = fmtSize(file.size);
      el.drop.hidden = true;
      el.fileInfo.hidden = false;
      restart(el.fileInfo, 'file');
    } else {
      el.fileInput.value = '';
      el.fileInfo.hidden = true;
      el.drop.hidden = false;
    }
    updateSendState();
  }

  var feedbackTimer = null;
  function showFeedback(ok, text) {
    clearTimeout(feedbackTimer);
    el.feedback.textContent = text;
    el.feedback.className = 'feedback ' + (ok ? 'is-ok' : 'is-err');
    el.feedback.setAttribute('role', ok ? 'status' : 'alert');
    el.feedback.hidden = false;
    if (ok) feedbackTimer = setTimeout(clearFeedback, 8000);
  }

  function clearFeedback() { clearTimeout(feedbackTimer); el.feedback.hidden = true; }

  function openPicker() { if (canInteract()) el.fileInput.click(); }

  el.pickBtn.addEventListener('click', function (e) { e.stopPropagation(); openPicker(); });
  el.swapBtn.addEventListener('click', openPicker);
  el.drop.addEventListener('click', openPicker);
  el.fileInput.addEventListener('change', function () {
    if (el.fileInput.files && el.fileInput.files[0]) { clearFeedback(); setFile(el.fileInput.files[0]); }
  });
  el.clearBtn.addEventListener('click', function () { clearFeedback(); setFile(null); });

  ['dragenter', 'dragover'].forEach(function (ev) {
    el.send.addEventListener(ev, function (e) {
      e.preventDefault();
      if (canInteract()) el.send.classList.add('is-over');
    });
  });
  el.send.addEventListener('dragleave', function (e) {
    if (!e.relatedTarget || !el.send.contains(e.relatedTarget)) el.send.classList.remove('is-over');
  });
  el.send.addEventListener('drop', function (e) {
    e.preventDefault();
    el.send.classList.remove('is-over');
    if (!canInteract()) return;
    var f = e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files[0];
    if (f) { clearFeedback(); setFile(f); }
  });
  // Soltar um arquivo fora da área não deve abri-lo no navegador.
  window.addEventListener('dragover', function (e) { e.preventDefault(); });
  window.addEventListener('drop', function (e) { e.preventDefault(); });

  /* ---------- Envio ---------- */

  function setProgress(visible, pct, text, busy) {
    el.progress.hidden = !visible;
    el.progressFill.style.width = pct + '%';
    el.progressFill.className = 'progress-fill' + (busy ? ' is-busy' : '');
    el.progressText.textContent = text;
  }

  function setSending(on) {
    state.sending = on;
    el.printSpin.hidden = !on;
    el.printLabel.textContent = on ? 'Enviando…' : 'Imprimir';
    updateSendState();
  }

  el.form.addEventListener('submit', function (e) {
    e.preventDefault();
    if (!state.file || !canInteract()) return;

    var fd = new FormData();
    if (state.file.lastModified) fd.append('last_modified', String(state.file.lastModified));
    fd.append('file', state.file, state.file.name);

    clearFeedback();
    setSending(true);
    setProgress(true, 0, 'Enviando…', false);

    var xhr = new XMLHttpRequest();
    xhr.open('POST', API.imprimir);
    xhr.timeout = 120000;

    function finish(ok, msg) {
      setProgress(false, 0, '', false);
      if (ok) setFile(null);
      setSending(false);
      showFeedback(ok, msg);
      refresh();
    }

    xhr.upload.onprogress = function (ev) {
      if (!ev.lengthComputable) return;
      var pct = Math.round((ev.loaded / ev.total) * 100);
      if (pct >= 100) setProgress(true, 100, 'Processando no servidor…', true);
      else setProgress(true, pct, 'Enviando… ' + pct + '%', false);
    };

    xhr.onload = function () {
      var data = null;
      try { data = JSON.parse(xhr.responseText); } catch (err) { data = null; }
      if (!data || typeof data !== 'object') {
        finish(false, 'Resposta inválida do servidor. Confira a fila antes de reenviar.');
        return;
      }
      if (xhr.status >= 200 && xhr.status < 300 && data.success === true) {
        finish(true, (data.message || 'Arquivo enviado para impressão.') + (data.job_id ? ' Trabalho #' + data.job_id + '.' : ''));
      } else {
        finish(false, data.message || data.error || ('Falha ao enviar o arquivo (HTTP ' + xhr.status + ').'));
      }
    };
    xhr.onerror = function () { finish(false, 'Falha de conexão. O arquivo não foi enviado; tente novamente.'); };
    xhr.ontimeout = function () { finish(false, 'O servidor demorou demais para responder. Confira a fila antes de reenviar.'); };
    xhr.onabort = function () { finish(false, 'Envio cancelado.'); };

    xhr.send(fd);
  });

  /* ---------- Tutorial Mobile ---------- */
  var tutModal = document.getElementById('mobileTutModal');
  var tutBtn = document.getElementById('mobileTutBtn');
  var closeTut = document.getElementById('closeMobileTut');
  var gotItBtn = document.getElementById('gotItBtn');

  if (tutBtn && tutModal) {
    tutBtn.addEventListener('click', function () { tutModal.hidden = false; });
  }
  if (closeTut && tutModal) {
    closeTut.addEventListener('click', function () { tutModal.hidden = true; });
  }
  if (gotItBtn && tutModal) {
    gotItBtn.addEventListener('click', function () {
      tutModal.hidden = true;
      try { localStorage.setItem('rps-mobile-tut-seen', 'true'); } catch (e) {}
    });
  }
  try {
    if (!localStorage.getItem('rps-mobile-tut-seen') && tutModal) {
      setTimeout(function () { tutModal.hidden = false; }, 800);
    }
  } catch (e) {}

  /* ---------- Início ---------- */

  renderPrinter('UNKNOWN', '—', null);
  updateSendState();
  pollLoop();
})();
