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
    if ($('ovHotspotSupported')) {
      $('ovHotspotSupported').textContent = hs.supported ? 'Sim (Disponível)' : 'Não Suportado';
      $('ovHotspotSupported').className = 'badge ' + (hs.supported ? 'badge-success' : 'badge-error');
    }
    if ($('ovHotspotState')) {
      $('ovHotspotState').textContent = hs.active ? 'Ativo' : 'Desativado';
      $('ovHotspotState').className = 'badge ' + (hs.active ? 'badge-success' : 'badge-neutral');
    }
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
    if ($('qrWifiSub')) $('qrWifiSub').textContent = 'Rede: ' + (hs.ssid || 'RustPrintServer');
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
    // 1. QR Code do Painel Web
    fetch('/api/qrcode/server')
      .then(function (r) { return r.text(); })
      .then(function (svg) {
        if (svg && svg.indexOf('<svg') !== -1) {
          if ($('qrContainer')) $('qrContainer').innerHTML = svg;
        }
      })
      .catch(function () { });

    // 2. QR Code de Conexão Wi-Fi (Hotspot)
    fetch('/api/qrcode/wifi')
      .then(function (r) { return r.text(); })
      .then(function (svg) {
        if (svg && svg.indexOf('<svg') !== -1) {
          if ($('qrWifiContainer')) $('qrWifiContainer').innerHTML = svg;
          if ($('wifiQrContainer')) $('wifiQrContainer').innerHTML = svg;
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

  // --- Cartaz de Autoatendimento em Alta Resolução (Folha A4 Impressa) ---
  function printPlacardSheet(data) {
    var printWin = window.open('', '_blank', 'width=800,height=900');
    if (!printWin) {
      showToast('Permita pop-ups para imprimir o Cartaz.', true);
      return;
    }

    var html = '<!DOCTYPE html><html><head><meta charset="utf-8">' +
      '<title>Cartaz de Impressão - ' + (data.printerName || 'Rust Print Server') + '</title>' +
      '<style>' +
      '@page { size: A4 portrait; margin: 10mm; }' +
      '* { box-sizing: border-box; margin: 0; padding: 0; }' +
      'body { font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif; color: #25282D; background: #FFFFFF; padding: 16px; }' +
      '.placard { border: 3px solid #25282D; border-radius: 16px; padding: 24px; position: relative; max-width: 780px; margin: 0 auto; box-shadow: 0 4px 20px rgba(0,0,0,0.06); }' +
      '.corner-accent { position: absolute; width: 16px; height: 16px; border: 3px solid #CE5A24; }' +
      '.ca-tl { top: 6px; left: 6px; border-right: none; border-bottom: none; }' +
      '.ca-tr { top: 6px; right: 6px; border-left: none; border-bottom: none; }' +
      '.ca-bl { bottom: 6px; left: 6px; border-right: none; border-top: none; }' +
      '.ca-br { bottom: 6px; right: 6px; border-left: none; border-top: none; }' +
      '.header { text-align: center; border-bottom: 2px dashed #E2E4E8; padding-bottom: 16px; margin-bottom: 20px; }' +
      '.brand-tag { display: inline-block; background: #CE5A24; color: #FFFFFF; font-weight: 800; font-size: 13px; letter-spacing: 1px; padding: 4px 14px; border-radius: 20px; text-transform: uppercase; margin-bottom: 8px; }' +
      '.title { font-size: 26px; font-weight: 900; color: #25282D; letter-spacing: -0.5px; margin-bottom: 4px; }' +
      '.subtitle { font-size: 14px; color: #656D76; font-weight: 500; }' +
      '.printer-badge { display: inline-flex; align-items: center; gap: 8px; background: #F4F5F6; border: 1px solid #D0D5DD; padding: 6px 14px; border-radius: 8px; font-size: 13px; font-weight: 600; margin-top: 10px; color: #25282D; }' +
      '.steps-container { display: grid; grid-template-columns: 1fr 1fr; gap: 20px; margin-bottom: 20px; }' +
      '.step-card { border: 2px solid #E2E4E8; border-radius: 12px; padding: 18px; display: flex; flex-direction: column; align-items: center; text-align: center; background: #FAFAFA; }' +
      '.step-num-badge { background: #25282D; color: #FFFFFF; font-size: 12px; font-weight: 800; padding: 4px 12px; border-radius: 6px; text-transform: uppercase; margin-bottom: 12px; letter-spacing: 0.5px; }' +
      '.step-card.active-step .step-num-badge { background: #CE5A24; }' +
      '.step-title { font-size: 16px; font-weight: 700; margin-bottom: 10px; color: #25282D; }' +
      '.qr-frame { background: #FFFFFF; border: 1px solid #D0D5DD; padding: 10px; border-radius: 10px; width: 190px; height: 190px; display: flex; align-items: center; justify-content: center; box-shadow: 0 2px 8px rgba(0,0,0,0.04); margin-bottom: 12px; }' +
      '.qr-frame svg { width: 100%; height: 100%; display: block; }' +
      '.info-pill { background: #FFFFFF; border: 1px solid #E2E4E8; border-radius: 6px; padding: 6px 10px; font-size: 12.5px; font-weight: 600; color: #25282D; margin-top: 4px; width: 100%; word-break: break-all; }' +
      '.info-pill span { color: #656D76; font-weight: 400; margin-right: 4px; }' +
      '.step-desc { font-size: 12px; color: #656D76; line-height: 1.4; margin-top: 8px; }' +
      '.footer-box { border-top: 2px dashed #E2E4E8; padding-top: 14px; text-align: center; display: flex; flex-direction: column; gap: 6px; }' +
      '.features-row { display: flex; justify-content: center; gap: 16px; font-size: 12px; font-weight: 600; color: #CE5A24; flex-wrap: wrap; }' +
      '.security-note { font-size: 11px; color: #8C94A0; margin-top: 4px; }' +
      '@media print { body { padding: 0; background: none; } .placard { box-shadow: none; border-color: #000000; } .no-print { display: none; } }' +
      '</style></head><body>' +
      '<div class="placard">' +
      '<div class="corner-accent ca-tl"></div><div class="corner-accent ca-tr"></div>' +
      '<div class="corner-accent ca-bl"></div><div class="corner-accent ca-br"></div>' +
      '<div class="header">' +
      '  <div class="brand-tag">Autoatendimento</div>' +
      '  <h1 class="title">Ponto de Impressão Sem Fio</h1>' +
      '  <p class="subtitle">Conecte seu celular ou notebook e envie seus arquivos diretamente</p>' +
      '  <div class="printer-badge">🖨️ Impressora: <strong>' + (data.printerName || 'Padrão do Sistema') + '</strong></div>' +
      '</div>' +
      '<div class="steps-container">' +
      '  <div class="step-card active-step">' +
      '    <div class="step-num-badge">Passo 1</div>' +
      '    <div class="step-title">Conectar ao Wi-Fi</div>' +
      '    <div class="qr-frame">' + (data.wifiSvg || '<div style="font-size:12px;color:#888;">QR Wi-Fi</div>') + '</div>' +
      '    <div class="info-pill"><span>Rede:</span><strong>' + (data.ssid || 'RustPrintServer') + '</strong></div>' +
      '    <div class="info-pill"><span>Senha:</span><strong>' + (data.pass || 'Impressora123') + '</strong></div>' +
      '    <div class="step-desc">Aponte a câmera do celular para conectar automaticamente sem digitar a senha.</div>' +
      '  </div>' +
      '  <div class="step-card active-step">' +
      '    <div class="step-num-badge">Passo 2</div>' +
      '    <div class="step-title">Abrir e Imprimir</div>' +
      '    <div class="qr-frame">' + (data.serverSvg || '<div style="font-size:12px;color:#888;">QR Web</div>') + '</div>' +
      '    <div class="info-pill" style="font-family:monospace; color:#CE5A24;">' + (data.serverUrl || 'http://192.168.137.1:8080') + '</div>' +
      '    <div class="info-pill"><span>Formatos:</span><strong>PDF, Fotos (JPG/PNG), TXT</strong></div>' +
      '    <div class="step-desc">Abra o site no navegador. Não é necessário instalar nenhum aplicativo!</div>' +
      '  </div>' +
      '</div>' +
      '<div class="footer-box">' +
      '  <div class="features-row">' +
      '    <span>✓ Sem instalação de App</span>' +
      '    <span>✓ Compatível com Android, iPhone, Windows e Mac</span>' +
      '    <span>✓ Impressão Rápida e Direta</span>' +
      '  </div>' +
      '  <p class="security-note">🔒 Segurança & Privacidade: Os documentos são impressos imediatamente e apagados da memória local.</p>' +
      '</div>' +
      '</div>' +
      '<script>window.onload = function() { setTimeout(function(){ window.print(); }, 250); };</script>' +
      '</body></html>';

    printWin.document.open();
    printWin.document.write(html);
    printWin.document.close();
  }

  // Ação de Imprimir Cartaz Duplo
  $('btnPrintQr').addEventListener('click', function () {
    var serverSvg = $('qrContainer').innerHTML;
    var wifiSvg = $('qrWifiContainer') ? $('qrWifiContainer').innerHTML : '';
    var url = $('qrUrlDisplay').textContent;
    var ssid = $('ovHotspotSsid').textContent || 'RustPrintServer';
    var pass = $('inputHotspotPass').value || 'Impressora123';
    var printerName = $('ovPrinterName').textContent || 'Padrão';

    if (!serverSvg || serverSvg.indexOf('<svg') === -1) {
      showToast('Aguarde os QR Codes serem carregados.', true);
      return;
    }

    printPlacardSheet({
      serverSvg: serverSvg,
      wifiSvg: wifiSvg,
      serverUrl: url,
      ssid: ssid,
      pass: pass,
      printerName: printerName
    });
  });

  $('btnPrintWifiQr').addEventListener('click', function () {
    var wifiSvg = $('wifiQrContainer') ? $('wifiQrContainer').innerHTML : '';
    var ssid = $('inputHotspotSsid').value || 'RustPrintServer';
    var pass = $('inputHotspotPass').value || 'Impressora123';
    var serverSvg = $('qrContainer').innerHTML;
    var url = $('qrUrlDisplay').textContent;
    var printerName = $('ovPrinterName').textContent || 'Padrão';

    printPlacardSheet({
      serverSvg: serverSvg,
      wifiSvg: wifiSvg,
      serverUrl: url,
      ssid: ssid,
      pass: pass,
      printerName: printerName
    });
  });

  // Controle de Alcance de Rede na Visão Geral
  var cachedInterfaces = [];
  function updateNetworkScopeOptions() {
    fetchJson('/api/interfaces').then(function (ifaces) {
      cachedInterfaces = ifaces || [];
    }).catch(function () {});
  }
  updateNetworkScopeOptions();

  if ($('ovNetworkScope')) {
    $('ovNetworkScope').addEventListener('change', function () {
      var val = this.value;
      if (val === 'local') {
        var localIp = '';
        for (var i = 0; i < cachedInterfaces.length; i++) {
          var ip = cachedInterfaces[i].ip;
          if (ip && ip !== '127.0.0.1' && ip.indexOf('192.168.137.') === -1) {
            localIp = ip;
            break;
          }
        }
        if (localIp) {
          postJson('/api/settings', { fixed_server_ip: localIp }).then(function () {
            showToast('Disparando sistema no Wi-Fi Local (' + localIp + '). Todos na rede podem imprimir!');
            refreshStatus();
            refreshQrCode();
          });
        } else {
          showToast('Nenhum IP de rede local Wi-Fi/Ethernet encontrado.', true);
        }
      } else if (val === 'hotspot') {
        postJson('/api/settings', { fixed_server_ip: '192.168.137.1' }).then(function () {
          showToast('Disparando sistema no Hotspot Wi-Fi (192.168.137.1).');
          refreshStatus();
          refreshQrCode();
        });
      } else {
        postJson('/api/settings', { fixed_server_ip: '' }).then(function () {
          showToast('Alcance definido para detecção automática.');
          refreshStatus();
          refreshQrCode();
        });
      }
    });
  }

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
