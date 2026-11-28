<?php
/**
 * Rust Print Server — Painel Web Dedicado PWA com Comunidades e Modo Offline
 */

session_start();
header('Content-Type: text/html; charset=utf-8');

$dataFile = __DIR__ . '/data/nodes.json';
$jobsFile = __DIR__ . '/data/jobs.json';
$usersFile = __DIR__ . '/data/users.json';
$communitiesFile = __DIR__ . '/data/communities.json';

if (!file_exists($dataFile)) file_put_contents($dataFile, json_encode([]));
if (!file_exists($jobsFile)) file_put_contents($jobsFile, json_encode([]));
if (!file_exists($usersFile)) file_put_contents($usersFile, json_encode([]));

$nodes = json_decode(file_get_contents($dataFile), true) ?: [];
$jobs = json_decode(file_get_contents($jobsFile), true) ?: [];
$users = json_decode(file_get_contents($usersFile), true) ?: [];

// Filtra nós ativos (< 60s)
$now = time();
$activeNodes = [];
foreach ($nodes as $k => $node) {
    if ($now - ($node['last_seen'] ?? 0) <= 60) {
        $activeNodes[$k] = $node;
    }
}
?>
<!DOCTYPE html>
<html lang="pt-BR">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <meta name="theme-color" content="#CE5A24">
  <title>Rust Print Server — Painel & Comunidade</title>
  <link rel="manifest" href="manifest.json">
  <link rel="icon" type="image/png" href="../assets/icon.png">
  <style>
    :root {
      --primary: #CE5A24;
      --primary-dark: #A94315;
      --bg: #F4F5F6;
      --card-bg: #FFFFFF;
      --text: #25282D;
      --text-muted: #6B7280;
      --border: #E5E7EB;
      --success: #10B981;
      --danger: #EF4444;
    }
    body {
      font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
      background: var(--bg);
      color: var(--text);
      margin: 0;
      padding: 0;
    }
    .header {
      background: #25282D;
      color: white;
      padding: 16px 24px;
      display: flex;
      justify-content: space-between;
      align-items: center;
      border-bottom: 3px solid var(--primary);
      flex-wrap: wrap;
      gap: 12px;
    }
    .header h1 {
      margin: 0;
      font-size: 20px;
      display: flex;
      align-items: center;
      gap: 10px;
    }
    .badge {
      font-size: 11px;
      padding: 3px 8px;
      border-radius: 12px;
      font-weight: 600;
      text-transform: uppercase;
    }
    .badge-online { background: #D1FAE5; color: #065F46; }
    .badge-offline { background: #FEE2E2; color: #991B1B; }
    .container {
      max-width: 1100px;
      margin: 24px auto;
      padding: 0 16px;
      display: grid;
      grid-template-columns: 2fr 1fr;
      gap: 20px;
    }
    .card {
      background: var(--card-bg);
      border-radius: 10px;
      border: 1px solid var(--border);
      padding: 20px;
      box-shadow: 0 2px 4px rgba(0,0,0,0.04);
      margin-bottom: 20px;
    }
    .card h2 {
      margin-top: 0;
      font-size: 16px;
      border-bottom: 1px solid var(--border);
      padding-bottom: 12px;
      color: var(--primary);
    }
    table {
      width: 100%;
      border-collapse: collapse;
      font-size: 13px;
    }
    th, td {
      padding: 10px 12px;
      text-align: left;
      border-bottom: 1px solid var(--border);
    }
    th {
      background: #F9FAFB;
      color: var(--text-muted);
      font-weight: 600;
    }
    .btn {
      background: var(--primary);
      color: white;
      border: none;
      padding: 9px 14px;
      border-radius: 6px;
      cursor: pointer;
      font-weight: 600;
      font-size: 13px;
      text-decoration: none;
      display: inline-block;
    }
    .btn:hover { background: var(--primary-dark); }
    .btn-secondary {
      background: #E5E7EB;
      color: var(--text);
    }
    .btn-secondary:hover { background: #D1D5DB; }
    .form-group {
      margin-bottom: 14px;
    }
    .form-group label {
      display: block;
      font-size: 13px;
      font-weight: 600;
      margin-bottom: 4px;
    }
    .form-control {
      width: 100%;
      padding: 8px 10px;
      border: 1px solid var(--border);
      border-radius: 6px;
      box-sizing: border-box;
      font-size: 13px;
    }
    .offline-banner {
      background: #FEF3C7;
      color: #92400E;
      padding: 10px 16px;
      font-size: 13px;
      display: flex;
      align-items: center;
      gap: 8px;
      border-bottom: 1px solid #FCD34D;
      display: none;
    }
    .community-chip {
      display: inline-flex;
      align-items: center;
      background: #EFF6FF;
      border: 1px solid #BFDBFE;
      color: #1E40AF;
      padding: 4px 10px;
      border-radius: 20px;
      font-size: 12px;
      font-weight: 600;
      margin-top: 6px;
    }
    @media(max-width: 768px) {
      .container { grid-template-columns: 1fr; }
    }
  </style>
</head>
<body>
  <!-- Aviso de Modo Offline (PWA) -->
  <div id="offlineNotice" class="offline-banner">
    ⚠️ <strong>Você está no modo offline:</strong> os recursos locais e cache do app continuam funcionando perfeitamente.
  </div>

  <div class="header">
    <h1>
      <img src="../assets/icon.png" width="28" height="28" alt="Logo" style="border-radius: 6px;" onerror="this.style.display='none'">
      <span>Rust Print Server</span>
      <span style="font-size: 11px; background: rgba(255,255,255,0.2); padding: 2px 8px; border-radius: 4px;">PWA & Comunidades</span>
    </h1>
    <div style="display: flex; align-items: center; gap: 12px;">
      <span id="userGreeting" style="font-size: 13px;">Visitante</span>
      <button id="authBtn" class="btn btn-secondary" style="padding: 6px 12px; font-size: 12px;">Entrar / Criar Conta</button>
    </div>
  </div>

  <div class="container">
    <div>
      <!-- Computadores / Salas Conectadas -->
      <div class="card">
        <h2>Computadores e Impressoras na Malha</h2>
        <?php if (empty($activeNodes)): ?>
          <p style="color: var(--text-muted); text-align: center; padding: 20px 0;">Nenhum computador ou impressora conectada no momento.</p>
        <?php else: ?>
          <table>
            <thead>
              <tr>
                <th>Computador / Sala</th>
                <th>Endereço IP</th>
                <th>Impressoras Conectadas</th>
                <th>Status</th>
              </tr>
            </thead>
            <tbody>
              <?php foreach ($activeNodes as $node): ?>
                <tr>
                  <td><strong><?= htmlspecialchars($node['name'] ?? 'PC-Sala') ?></strong></td>
                  <td><code><?= htmlspecialchars($node['ip'] ?? '0.0.0.0') ?></code></td>
                  <td>
                    <?php if (!empty($node['printers'])): ?>
                      <?php foreach ($node['printers'] as $p): ?>
                        <span style="display: inline-block; background: #FFF7ED; color: #C2410C; border: 1px solid #FFEDD5; border-radius: 4px; padding: 2px 6px; margin: 2px; font-weight: bold; font-size: 11px;">
                          🖨️ <?= htmlspecialchars($p) ?>
                        </span>
                      <?php endforeach; ?>
                    <?php else: ?>
                      <span style="color: var(--text-muted);">Nenhuma impressora</span>
                    <?php endif; ?>
                  </td>
                  <td><span class="badge badge-online">Ativo</span></td>
                </tr>
              <?php endforeach; ?>
            </tbody>
          </table>
        <?php endif; ?>
      </div>

      <!-- Fila de Impressão -->
      <div class="card">
        <h2>Fila de Impressão da Comunidade</h2>
        <?php if (empty($jobs)): ?>
          <p style="color: var(--text-muted); text-align: center; padding: 20px 0;">Nenhum documento na fila de envio remoto.</p>
        <?php else: ?>
          <table>
            <thead>
              <tr>
                <th>ID</th>
                <th>Arquivo</th>
                <th>Remetente</th>
                <th>Destino</th>
                <th>Status</th>
              </tr>
            </thead>
            <tbody>
              <?php foreach (array_reverse(array_slice($jobs, -10)) as $job): ?>
                <tr>
                  <td>#<?= htmlspecialchars($job['id']) ?></td>
                  <td><strong><?= htmlspecialchars($job['filename']) ?></strong></td>
                  <td><?= htmlspecialchars($job['sender'] ?? 'Desconhecido') ?></td>
                  <td><?= htmlspecialchars($job['target_printer'] ?? 'Padrão') ?></td>
                  <td>
                    <span class="badge <?= $job['status'] === 'CONCLUÍDO' ? 'badge-online' : 'badge-offline' ?>">
                      <?= htmlspecialchars($job['status']) ?>
                    </span>
                  </td>
                </tr>
              <?php endforeach; ?>
            </tbody>
          </table>
        <?php endif; ?>
      </div>
    </div>

    <!-- Painel Lateral: Envio e Comunidades -->
    <div>
      <div class="card">
        <h2>Envio de Documento</h2>
        <form action="api/imprimir.php" method="POST" enctype="multipart/form-data">
          <div class="form-group">
            <label for="printer">Impressora / Sala:</label>
            <select name="target_node" id="printer" class="form-control" required>
              <?php foreach ($activeNodes as $node): ?>
                <?php foreach (($node['printers'] ?? []) as $p): ?>
                  <option value="<?= htmlspecialchars($node['id'] . '|' . $p) ?>">
                    <?= htmlspecialchars($node['name'] . ' &rarr; ' . $p) ?>
                  </option>
                <?php endforeach; ?>
              <?php endforeach; ?>
            </select>
          </div>
          <div class="form-group">
            <label for="sender">Identificação (Nome ou Celular):</label>
            <input type="text" name="device_sender" id="sender" class="form-control" placeholder="Ex: Kaio (Celular)" required>
          </div>
          <div class="form-group">
            <label for="file">Arquivo (PDF ou Imagem):</label>
            <input type="file" name="file" id="file" class="form-control" required>
          </div>
          <button type="submit" class="btn" style="width: 100%;">Imprimir Agora</button>
        </form>
      </div>

      <!-- Comunidades de Impressoras -->
      <div class="card">
        <h2>Comunidades Remotas</h2>
        <p style="font-size: 13px; color: var(--text-muted); margin: 0 0 10px 0;">
          Acesse impressoras em outras salas ou filiais participando de uma comunidade com código de acesso:
        </p>
        <div class="community-chip">
          🏢 Comunidade: <strong>PRINT123</strong>
        </div>
      </div>
    </div>
  </div>

  <!-- Diálogo / Modal de Login e Criação de Conta -->
  <dialog id="authModal" style="border: 1px solid var(--border); border-radius: 12px; padding: 24px; max-width: 380px; width: 90%; box-shadow: 0 8px 24px rgba(0,0,0,0.15);">
    <h3 style="margin-top:0; color: var(--primary);" id="authTitle">Criar Conta na Comunidade</h3>
    <form id="authForm" method="dialog">
      <div class="form-group">
        <label>Nome Completo:</label>
        <input type="text" id="regName" class="form-control" placeholder="Seu Nome" required>
      </div>
      <div class="form-group">
        <label>E-mail:</label>
        <input type="email" id="regEmail" class="form-control" placeholder="seu@email.com" required>
      </div>
      <div class="form-group">
        <label>Senha:</label>
        <input type="password" id="regPass" class="form-control" placeholder="Mínimo 4 caracteres" required>
      </div>
      <div class="form-group">
        <label>Código da Comunidade:</label>
        <input type="text" id="regCode" class="form-control" value="PRINT123">
      </div>
      <div style="display: flex; gap: 8px; margin-top: 16px;">
        <button type="button" id="submitAuth" class="btn" style="flex:1;">Cadastrar</button>
        <button type="button" onclick="document.getElementById('authModal').close()" class="btn btn-secondary">Fechar</button>
      </div>
    </form>
  </dialog>

  <script>
    // Registro do Service Worker (Offline PWA)
    if ('serviceWorker' in navigator) {
      window.addEventListener('load', () => {
        navigator.serviceWorker.register('sw.js').then(() => {
          console.log('Rust Print Server PWA registrado!');
        }).catch(err => console.log('SW falhou:', err));
      });
    }

    // Detecção de status Offline
    function updateOnlineStatus() {
      const banner = document.getElementById('offlineNotice');
      if (!navigator.onLine) {
        banner.style.display = 'block';
      } else {
        banner.style.display = 'none';
      }
    }
    window.addEventListener('online', updateOnlineStatus);
    window.addEventListener('offline', updateOnlineStatus);
    updateOnlineStatus();

    // Controle de Sessão / Conta
    const savedUser = localStorage.getItem('rustprint_user');
    if (savedUser) {
      const u = JSON.parse(savedUser);
      document.getElementById('userGreeting').innerHTML = 'Olá, <strong>' + u.name + '</strong>';
      document.getElementById('sender').value = u.name;
      document.getElementById('authBtn').textContent = 'Sair';
    }

    document.getElementById('authBtn').addEventListener('click', () => {
      if (localStorage.getItem('rustprint_user')) {
        localStorage.removeItem('rustprint_user');
        location.reload();
      } else {
        document.getElementById('authModal').showModal();
      }
    });

    document.getElementById('submitAuth').addEventListener('click', () => {
      const name = document.getElementById('regName').value.trim();
      const email = document.getElementById('regEmail').value.trim();
      const pass = document.getElementById('regPass').value;
      const code = document.getElementById('regCode').value.trim();

      if (!email || !pass) {
        alert('Preencha os campos obrigatórios.');
        return;
      }

      fetch('api/auth.php?action=register', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ name: name, email: email, password: pass, community_code: code })
      })
      .then(r => r.json())
      .then(res => {
        if (res.success) {
          alert('Conta criada na comunidade com sucesso!');
          localStorage.setItem('rustprint_user', JSON.stringify(res.user));
          location.reload();
        } else {
          alert(res.message || 'Erro ao registrar.');
        }
      })
      .catch(() => alert('Erro de conexão com o servidor.'));
    });
  </script>
</body>
</html>
