(function () {
  'use strict';

  var currentTheme = 'system';
  var serverRunning = true;
  var currentIp = '127.0.0.1';
  var currentPort = 8080;

  function $(id) { return document.getElementById(id); }

  function showToast(message, isError) {
    var toast = $('toast');
    toast.textContent = message;
    toast.style.background = isError ? 'var(--err)' : 'var(--graphite)';
    toast.classList.add('show');
    setTimeout(function () { toast.classList.remove('show'); }, 3500);
  }

  // --- Navegação por Abas ---
  var navItems = document.querySelectorAll('.nav-item');
  var tabPanes = document.querySelectorAll('.tab-pane');

  navItems.forEach(function (btn) {
    btn.addEventListener('click', function () {
      var targetId = btn.getAttribute('data-tab');
      navItems.forEach(function (b) { b.classList.remove('active'); });
      tabPanes.forEach(function (p) { p.classList.remove('active'); });
      btn.classList.add('active');
      var targetPane = $(targetId);
      if (targetPane) targetPane.classList.add('active');
    });
  });

  // --- Gerenciamento de Temas ---
  function applyTheme(theme) {
    currentTheme = theme;
    var isDark = false;
    if (theme === 'dark') {
      isDark = true;
    } else if (theme === 'light') {
      isDark = false;
    } else {
      isDark = window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches;
    }
    document.documentElement.setAttribute('data-theme', isDark ? 'dark' : 'light');
    $('themeLabel').textContent = isDark ? 'Modo Escuro' : 'Modo Claro';
    try { localStorage.setItem('rps-desktop-theme', theme); } catch (e) { }
  }

  $('themeToggleBtn').addEventListener('click', function () {
    var next = (currentTheme === 'light') ? 'dark' : (currentTheme === 'dark' ? 'system' : 'light');
    applyTheme(next);
  });

  if (window.matchMedia) {
    window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', function () {
      if (currentTheme === 'system') applyTheme('system');
    });
  }

  // --- API Calls ---
  function fetchJson(url, options) {
    return fetch(url, options).then(function (res) {
      return res.json().then(function (data) {
        if (!res.ok) throw new Error(data.message || data.error || 'Erro HTTP ' + res.status);
        return data;
      });
    });
  }

  function postJson(url, body) {
    return fetchJson(url, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body || {})
    });
  }

  // --- Atualização de Dados ---
  function refreshStatus() {
    fetchJson('/api/status').then(function (data) {
      if (data && data.server) {
        serverRunning = data.server.running;
        currentIp = data.server.ip || '127.0.0.1';
        currentPort = data.server.port || 8080;

        $('ovServerStatus').textContent = serverRunning ? 'Iniciado' : 'Parado';
        $('ovServerStatus').className = 'badge ' + (serverRunning ? 'badge-success' : 'badge-error');
        $('btnToggleServer').textContent = serverRunning ? 'Parar Servidor' : 'Iniciar Servidor';
        $('footerDot').className = 'status-dot ' + (serverRunning ? 'dot-online' : 'dot-offline');
        $('footerStatus').textContent = serverRunning ? 'Servidor Ativo' : 'Servidor Inativo';

        $('ovServerIp').textContent = currentIp;
        $('ovServerPort').textContent = currentPort;

        var fullUrl = 'http://' + currentIp + ':' + currentPort;
        $('qrUrlDisplay').textContent = fullUrl;

        if (data.uptime_secs !== undefined) {
          var m = Math.floor(data.uptime_secs / 60);
          var s = data.uptime_secs % 60;
          $('ovServerUptime').textContent = m + 'm ' + s + 's';
        }
      }

      if (data && data.printer) {
        $('ovPrinterName').textContent = data.printer.name || 'Padrão do Sistema';
        $('ovPrinterStatus').textContent = data.printer.status || 'UNKNOWN';
        $('ovPrinterStatus').className = 'badge ' + (data.printer.status === 'ONLINE' ? 'badge-success' : 'badge-error');
        $('ovPrinterMode').textContent = data.printer.mock ? 'MOCK' : 'REAL';
        $('ovPrinterMode').className = 'badge ' + (data.printer.mock ? 'badge-warning' : 'badge-success');
        $('printerModeDetail').textContent = data.printer.mock ? 'MOCK (Simulação)' : 'REAL (Spooler do Windows)';
      }

      if (data && data.hotspot) {
        updateHotspotUI(data.hotspot);
      }

      if (data && data.devices_count !== undefined) {
        $('ovDevicesCount').textContent = data.devices_count;
      }
    }).catch(function (err) {
      console.warn('Erro ao consultar status:', err);
    });
  }

  function updateHotspotUI(hs) {
    if (!hs) return;
    $('ovHotspotState').textContent = hs.active ? 'Ativo' : 'Desativado';
    $('ovHotspotState').className = 'badge ' + (hs.active ? 'badge-success' : 'badge-neutral');
    $('ovHotspotSsid').textContent = hs.ssid || 'RustPrintServer';
    $('ovHotspotIp').textContent = hs.ip_address || '192.168.137.1';
    $('ovHotspotClients').textContent = hs.client_count || 0;

    $('diagAdapterName').textContent = hs.adapter_name || (hs.has_wifi_adapter ? 'Adaptador Wi-Fi' : 'Nenhum adaptador detectado');
    $('diagSupported').textContent = hs.supported ? 'Sim' : 'Não suportado pelo driver';
    $('diagSupported').className = 'badge ' + (hs.supported ? 'badge-success' : 'badge-error');
    $('diagState').textContent = hs.operational_state || (hs.active ? 'On' : 'Off');
    $('diagState').className = 'badge ' + (hs.active ? 'badge-success' : 'badge-neutral');
    $('diagDetails').textContent = hs.details || 'Nenhum erro registrado';

    if (hs.ssid) $('inputHotspotSsid').value = hs.ssid;
    if (hs.passphrase) $('inputHotspotPass').value = hs.passphrase;
  }

  function refreshHotspot() {
    fetchJson('/api/hotspot/status').then(function (hs) {
      updateHotspotUI(hs);
      showToast('Status do Hotspot verificado com sucesso.');
    }).catch(function (err) {
      showToast('Erro ao consultar Hotspot: ' + err.message, true);
    });
  }

  function refreshQrCode() {
    fetch('/api/qrcode/server')
      .then(function (r) { return r.text(); })
      .then(function (svg) {
        if (svg && svg.indexOf('<svg') !== -1) {
          $('qrContainer').innerHTML = svg;
        }
      })
      .catch(function () { });
  }

  function refreshQueue() {
    fetchJson('/api/fila').then(function (data) {
      var tbody = $('queueTableBody');
      tbody.innerHTML = '';
      $('ovQueueCount').textContent = (data.queue && data.queue.length) || 0;

      if (!data.queue || data.queue.length === 0) {
        tbody.innerHTML = '<tr><td colspan="4" class="text-center">Nenhum trabalho na fila de impressão.</td></tr>';
        return;
      }

      data.queue.forEach(function (j) {
        var tr = document.createElement('tr');
        var badgeCls = j.status === 'COMPLETED' ? 'badge-success' : (j.status === 'ERROR' ? 'badge-error' : 'badge-warning');
        tr.innerHTML = '<td><code>' + (j.id || '—') + '</code></td>' +
          '<td><strong>' + (j.filename || 'Sem nome') + '</strong></td>' +
          '<td><span class="badge ' + badgeCls + '">' + (j.status || 'QUEUED') + '</span></td>' +
          '<td>' + (j.submitted_at || '—') + '</td>';
        tbody.appendChild(tr);
      });
    }).catch(function () { });
  }

  function refreshDevices() {
    fetchJson('/api/devices').then(function (devices) {
      var tbody = $('devicesTableBody');
      tbody.innerHTML = '';
      if (!devices || devices.length === 0) {
        tbody.innerHTML = '<tr><td colspan="4" class="text-center">Nenhum dispositivo cliente detectado na rede local.</td></tr>';
        return;
      }
      devices.forEach(function (d) {
        var tr = document.createElement('tr');
        tr.innerHTML = '<td><strong>' + d.ip + '</strong></td>' +
          '<td><code>' + d.mac + '</code></td>' +
          '<td>' + d.interface_type + '</td>' +
          '<td><span class="badge badge-success">Ativo</span></td>';
        tbody.appendChild(tr);
      });
    }).catch(function () { });
  }

  function refreshPrinters() {
    fetchJson('/api/printers').then(function (res) {
      var tbody = $('printersTableBody');
      tbody.innerHTML = '';
      if (!res.printers || res.printers.length === 0) {
        tbody.innerHTML = '<tr><td colspan="5" class="text-center">Nenhuma impressora encontrada no Windows.</td></tr>';
        return;
      }
      res.printers.forEach(function (p) {
        var tr = document.createElement('tr');
        var isSelected = res.selected === p.name || (!res.selected && p.is_default);
        var actionBtn = isSelected
          ? '<span class="badge badge-success">Ativa</span>'
          : '<button class="btn btn-secondary btn-sm btn-select-printer" data-name="' + p.name + '">Usar</button>';

        tr.innerHTML = '<td><strong>' + p.name + '</strong></td>' +
          '<td>' + (p.port || '—') + '</td>' +
          '<td>' + (p.is_default ? 'Sim' : 'Não') + '</td>' +
          '<td><span class="badge ' + (p.status === 'ONLINE' ? 'badge-success' : 'badge-error') + '">' + p.status + '</span></td>' +
          '<td>' + actionBtn + '</td>';
        tbody.appendChild(tr);
      });

      document.querySelectorAll('.btn-select-printer').forEach(function (btn) {
        btn.addEventListener('click', function () {
          var name = btn.getAttribute('data-name');
          postJson('/api/printers/select', { printer: name }).then(function () {
            showToast('Impressora "' + name + '" selecionada.');
            refreshPrinters();
            refreshStatus();
          }).catch(function (e) {
            showToast('Erro ao selecionar: ' + e.message, true);
          });
        });
      });
    }).catch(function () { });
  }

  function refreshLogs() {
    fetchJson('/api/logs').then(function (data) {
      var tbody = $('logsTableBody');
      tbody.innerHTML = '';
      if (!data.logs || data.logs.length === 0) {
        tbody.innerHTML = '<tr><td colspan="4" class="text-center">Nenhum evento registrado ainda.</td></tr>';
        return;
      }
      data.logs.slice(0, 10).forEach(function (l) {
        var tr = document.createElement('tr');
        var isOk = l.result === 'SUCCESS' || l.result === 'MOCK';
        tr.innerHTML = '<td>' + (l.printed_at || '—') + '</td>' +
          '<td>' + (l.filename || '—') + '</td>' +
          '<td><span class="badge ' + (isOk ? 'badge-success' : 'badge-error') + '">' + l.result + '</span></td>' +
          '<td>' + (l.error || 'Sucesso') + '</td>';
        tbody.appendChild(tr);
      });
    }).catch(function () { });
  }

  function loadNetworkInterfaces(currentFixedIp) {
    fetchJson('/api/interfaces').then(function (list) {
      var select = $('cfgInterfaceSelect');
      select.innerHTML = '<option value="">Detecção Automática (Priorizar Hotspot)</option>';
      if (!list || list.length === 0) return;

      list.forEach(function (iface) {
        var opt = document.createElement('option');
        opt.value = iface.ip;
        var label = iface.name + ' (' + iface.ip + ')';
        if (iface.is_wifi && !iface.is_hotspot) {
          label += ' — Wi-Fi Doméstico / Maior Alcance';
        } else if (iface.is_hotspot) {
          label += ' — Hotspot';
        }
        opt.textContent = label;
        if (currentFixedIp && currentFixedIp === iface.ip) {
          opt.selected = true;
        }
        select.appendChild(opt);
      });
    }).catch(function () {});
  }

  $('cfgInterfaceSelect').addEventListener('change', function () {
    var val = this.value;
    $('cfgFixedIp').value = val;
  });

  function loadSettings() {
    fetchJson('/api/settings').then(function (cfg) {
      if (!cfg) return;
      $('cfgPort').value = cfg.port || 8080;
      $('cfgHost').value = cfg.bind_host || '0.0.0.0';
      $('cfgUploadMb').value = cfg.max_upload_mb || 25;
      $('cfgAutoStartServer').checked = cfg.auto_start_server !== false;
      $('cfgAutoStartHotspot').checked = !!cfg.auto_start_hotspot;
      $('cfgHotspotSsid').value = cfg.hotspot_ssid || 'RustPrintServer';
      $('cfgHotspotPass').value = cfg.hotspot_password || 'Impressora123';
      $('cfgFixedIp').value = cfg.fixed_server_ip || '';
      $('cfgTheme').value = cfg.theme || 'system';
      $('cfgMinimizeToTray').checked = cfg.minimize_to_tray !== false;
      $('cfgCloseToTray').checked = !!cfg.close_to_tray;
      if (cfg.theme) applyTheme(cfg.theme);
      loadNetworkInterfaces(cfg.fixed_server_ip);
    }).catch(function () { });
  }

  // --- Ações de Botões ---
  $('btnRefreshAll').addEventListener('click', function () {
    refreshStatus();
    refreshQrCode();
    refreshQueue();
    refreshLogs();
    showToast('Painel atualizado.');
  });

  function printSvgQr(svgHtml, titleText, subtitleText) {
    var printWin = window.open('', '_blank', 'width=600,height=700');
    if (!printWin) {
      showToast('Permita pop-ups para imprimir o QR Code.', true);
      return;
    }
    printWin.document.open();
    printWin.document.write('<!DOCTYPE html><html><head><meta charset="utf-8"><title>' + titleText + '</title>' +
      '<style>' +
      'body { font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif; display: flex; flex-direction: column; align-items: center; justify-content: center; min-height: 90vh; margin: 0; padding: 20px; text-align: center; color: #25282D; }' +
      '.card { border: 2px dashed #CE5A24; border-radius: 12px; padding: 32px; max-width: 420px; box-shadow: 0 4px 12px rgba(0,0,0,0.08); }' +
      'h1 { color: #CE5A24; margin: 0 0 10px 0; font-size: 24px; }' +
      'p { font-size: 15px; margin: 8px 0; color: #555; }' +
      '.qr-box { margin: 24px auto; width: 260px; height: 260px; }' +
      '.qr-box svg { width: 100%; height: 100%; }' +
      '.url-pill { background: #F4F5F6; padding: 8px 16px; border-radius: 20px; font-weight: 600; font-family: monospace; font-size: 14px; word-break: break-all; margin-top: 14px; display: inline-block; }' +
      '@media print { .no-print { display: none; } body { min-height: auto; } .card { box-shadow: none; border-color: #333; } }' +
      '</style></head><body>' +
      '<div class="card">' +
      '<h1>' + titleText + '</h1>' +
      '<p>' + subtitleText + '</p>' +
      '<div class="qr-box">' + svgHtml + '</div>' +
      (subtitleText.indexOf('http') !== -1 ? '<div class="url-pill">' + subtitleText + '</div>' : '') +
      '<p style="font-size:12px; color:#888; margin-top:20px;">Rust Print Server — Ponto de Impressão</p>' +
      '</div>' +
      '<script>window.onload = function() { window.print(); };</script>' +
      '</body></html>');
    printWin.document.close();
  }

  $('btnPrintQr').addEventListener('click', function () {
    var svg = $('qrContainer').innerHTML;
    var url = $('qrUrlDisplay').textContent;
    if (!svg || svg.indexOf('<svg') === -1) {
      showToast('QR Code ainda não foi gerado.', true);
      return;
    }
    printSvgQr(svg, 'Acesse o Painel de Impressão', url);
  });

  $('btnPrintWifiQr').addEventListener('click', function () {
    var svg = $('wifiQrContainer').innerHTML;
    var ssid = $('inputHotspotSsid').value || 'RustPrintServer';
    if (!svg || svg.indexOf('<svg') === -1) {
      showToast('Gere o QR Code Wi-Fi primeiro.', true);
      return;
    }
    printSvgQr(svg, 'Conecte-se ao Wi-Fi', 'Rede: ' + ssid);
  });

  $('btnCopyUrl').addEventListener('click', function () {
    var url = $('qrUrlDisplay').textContent;
    if (navigator.clipboard) {
      navigator.clipboard.writeText(url).then(function () {
        showToast('Endereço copiado: ' + url);
      });
    } else {
      showToast('Endereço: ' + url);
    }
  });

  $('btnOpenBrowser').addEventListener('click', function () {
    var url = $('qrUrlDisplay').textContent;
    window.open(url, '_blank');
  });

  $('btnToggleServer').addEventListener('click', function () {
    var endpoint = serverRunning ? '/api/server/stop' : '/api/server/start';
    postJson(endpoint).then(function (res) {
      showToast(res.message || 'Servidor alterado.');
      refreshStatus();
    }).catch(function (e) {
      showToast(e.message, true);
    });
  });

  $('btnRestartServer').addEventListener('click', function () {
    postJson('/api/server/restart').then(function () {
      showToast('Servidor reiniciado com sucesso.');
      refreshStatus();
    }).catch(function (e) {
      showToast(e.message, true);
    });
  });

  function toggleMockMode() {
    postJson('/api/printers/mode').then(function (res) {
      showToast('Modo de operação alterado para: ' + (res.mock ? 'MOCK' : 'REAL'));
      refreshStatus();
      refreshPrinters();
    }).catch(function (e) {
      showToast(e.message, true);
    });
  }
  $('btnToggleMock').addEventListener('click', toggleMockMode);
  $('btnToggleModeTab').addEventListener('click', toggleMockMode);

  // Hotspot controls
  function startHotspotAction() {
    var ssid = $('inputHotspotSsid').value.trim();
    var pass = $('inputHotspotPass').value.trim();
    showToast('Iniciando Hotspot Wi-Fi…');
    postJson('/api/hotspot/start', { ssid: ssid, password: pass }).then(function (res) {
      showToast(res.message || 'Hotspot iniciado.');
      refreshStatus();
      refreshHotspot();
      refreshQrCode();
    }).catch(function (e) {
      showToast('Falha ao iniciar Hotspot: ' + e.message, true);
    });
  }

  function stopHotspotAction() {
    showToast('Parando Hotspot Wi-Fi…');
    postJson('/api/hotspot/stop').then(function (res) {
      showToast(res.message || 'Hotspot parado.');
      refreshStatus();
      refreshHotspot();
      refreshQrCode();
    }).catch(function (e) {
      showToast('Falha ao parar Hotspot: ' + e.message, true);
    });
  }

  $('btnStartHotspot').addEventListener('click', startHotspotAction);
  $('btnStartHotspotTab').addEventListener('click', startHotspotAction);
  $('btnStopHotspot').addEventListener('click', stopHotspotAction);
  $('btnStopHotspotTab').addEventListener('click', stopHotspotAction);

  $('btnRestartHotspotTab').addEventListener('click', function () {
    showToast('Reiniciando Hotspot…');
    var ssid = $('inputHotspotSsid').value.trim();
    var pass = $('inputHotspotPass').value.trim();
    postJson('/api/hotspot/restart', { ssid: ssid, password: pass }).then(function (res) {
      showToast(res.message || 'Hotspot reiniciado.');
      refreshStatus();
      refreshHotspot();
    }).catch(function (e) {
      showToast(e.message, true);
    });
  });

  $('btnShowWifiQr').addEventListener('click', function () {
    var box = $('wifiQrBox');
    box.hidden = false;
    fetch('/api/qrcode/wifi')
      .then(function (r) { return r.text(); })
      .then(function (svg) {
        $('wifiQrContainer').innerHTML = svg;
        $('btnPrintWifiQr').hidden = false;
        showToast('QR Code Wi-Fi gerado.');
      })
      .catch(function () { });
  });

  $('btnRefreshPrinters').addEventListener('click', refreshPrinters);
  $('btnRefreshHotspot').addEventListener('click', refreshHotspot);
  $('btnRefreshDevices').addEventListener('click', refreshDevices);
  $('btnRefreshQueue').addEventListener('click', refreshQueue);

  $('btnSaveSettings').addEventListener('click', function () {
    var payload = {
      port: parseInt($('cfgPort').value, 10) || 8080,
      bind_host: $('cfgHost').value.trim() || '0.0.0.0',
      max_upload_mb: parseInt($('cfgUploadMb').value, 10) || 25,
      auto_start_server: $('cfgAutoStartServer').checked,
      auto_start_hotspot: $('cfgAutoStartHotspot').checked,
      hotspot_ssid: $('cfgHotspotSsid').value.trim() || 'RustPrintServer',
      hotspot_password: $('cfgHotspotPass').value.trim() || 'Impressora123',
      fixed_server_ip: $('cfgFixedIp').value.trim() || null,
      theme: $('cfgTheme').value,
      minimize_to_tray: $('cfgMinimizeToTray').checked,
      close_to_tray: $('cfgCloseToTray').checked
    };

    postJson('/api/settings', payload).then(function () {
      showToast('Configurações salvas com sucesso!');
      applyTheme(payload.theme);
      refreshStatus();
    }).catch(function (e) {
      showToast('Erro ao salvar: ' + e.message, true);
    });
  });

  // --- Tutorial Modal Control ---
  var currentTutStep = 1;
  var totalTutSteps = 3;

  function setTutorialStep(step) {
    currentTutStep = step;
    document.querySelectorAll('.tut-slide').forEach(function (el) {
      el.classList.toggle('active', parseInt(el.getAttribute('data-step'), 10) === step);
    });
    document.querySelectorAll('.tut-dot').forEach(function (el) {
      el.classList.toggle('active', parseInt(el.getAttribute('data-step'), 10) === step);
    });
    $('tutStepNum').textContent = step;
    $('btnPrevTutorial').disabled = (step === 1);
    $('btnNextTutorial').textContent = (step === totalTutSteps ? 'Concluir' : 'Próximo');
  }

  $('btnOpenTutorial').addEventListener('click', function () {
    setTutorialStep(1);
    $('tutorialModal').hidden = false;
  });

  $('btnCloseTutorial').addEventListener('click', function () {
    $('tutorialModal').hidden = true;
  });

  $('btnNextTutorial').addEventListener('click', function () {
    if (currentTutStep < totalTutSteps) {
      setTutorialStep(currentTutStep + 1);
    } else {
      $('tutorialModal').hidden = true;
      try { localStorage.setItem('rps-tutorial-seen', 'true'); } catch (e) {}
    }
  });

  $('btnPrevTutorial').addEventListener('click', function () {
    if (currentTutStep > 1) {
      setTutorialStep(currentTutStep - 1);
    }
  });

  document.querySelectorAll('.tut-dot').forEach(function (el) {
    el.addEventListener('click', function () {
      var s = parseInt(el.getAttribute('data-step'), 10);
      if (s) setTutorialStep(s);
    });
  });

  // Abre tutorial no 1º uso
  try {
    if (!localStorage.getItem('rps-tutorial-seen')) {
      setTimeout(function () {
        setTutorialStep(1);
        $('tutorialModal').hidden = false;
      }, 700);
    }
  } catch (e) {}

  // --- Inicialização e Polling ---
  var savedTheme = 'system';
  try { savedTheme = localStorage.getItem('rps-desktop-theme') || 'system'; } catch (e) { }
  applyTheme(savedTheme);

  refreshStatus();
  refreshQrCode();
  refreshQueue();
  refreshPrinters();
  refreshDevices();
  refreshLogs();
  loadSettings();

  setInterval(function () {
    refreshStatus();
    refreshQueue();
  }, 3500);

})();
