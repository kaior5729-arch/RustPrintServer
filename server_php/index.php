<?php
/**
 * Rust Print Server — Servidor Central Dedicado (PHP Simples e Barato)
 * Compatível com qualquer hospedagem cPanel, VPS, Apache ou Nginx com PHP 7.4+.
 * 
 * Funcionalidades:
 * - Painel Administrativo Web Completo
 * - Gerenciamento de Nós (PCs das Salas 1, 2, etc.)
 * - Roteamento Remoto de Trabalhos de Impressão
 * - API REST para o App Mobile e Servidores Rust
 */

session_start();
header('Content-Type: text/html; charset=utf-8');

$dataFile = __DIR__ . '/data/nodes.json';
$jobsFile = __DIR__ . '/data/jobs.json';

if (!file_exists($dataFile)) file_put_contents($dataFile, json_encode([]));
if (!file_exists($jobsFile)) file_put_contents($jobsFile, json_encode([]));

$nodes = json_decode(file_get_contents($dataFile), true) ?: [];
$jobs = json_decode(file_get_contents($jobsFile), true) ?: [];

// Limpa nós inativos (> 30s)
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
  <title>Rust Print Server — Painel Central Dedicado</title>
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
      padding: 8px 14px;
      border-radius: 6px;
      cursor: pointer;
      font-weight: 600;
      font-size: 13px;
      text-decoration: none;
      display: inline-block;
    }
    .btn:hover { background: var(--primary-dark); }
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
    @media(max-width: 768px) {
      .container { grid-template-columns: 1fr; }
    }
  </style>
</head>
<body>
  <div class="header">
    <h1>
      <span>Rust Print Server</span>
      <span style="font-size: 12px; background: rgba(255,255,255,0.2); padding: 2px 8px; border-radius: 4px;">Servidor Dedicado Central</span>
    </h1>
    <div style="font-size: 13px;">
      Total de Salas/PCs Conectados: <strong><?= count($activeNodes) ?></strong>
    </div>
  </div>

  <div class="container">
    <div>
      <!-- Computadores / Salas Conectadas -->
      <div class="card">
        <h2>Computadores Conectados na Malha Empresarial</h2>
        <?php if (empty($activeNodes)): ?>
          <p style="color: var(--text-muted); text-align: center; padding: 20px 0;">Nenhum computador ou impressora conectada no momento.</p>
        <?php else: ?>
          <table>
            <thead>
              <tr>
                <th>Computador / Sala</th>
                <th>Endereço IP</th>
                <th>Impressoras Físicas Conectadas</th>
                <th>Última Conexão</th>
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
                  <td><?= date('H:i:s', $node['last_seen']) ?></td>
                </tr>
              <?php endforeach; ?>
            </tbody>
          </table>
        <?php endif; ?>
      </div>

      <!-- Fila Global de Impressão -->
      <div class="card">
        <h2>Fila Global de Impressão</h2>
        <?php if (empty($jobs)): ?>
          <p style="color: var(--text-muted); text-align: center; padding: 20px 0;">Nenhum documento na fila de envio remoto.</p>
        <?php else: ?>
          <table>
            <thead>
              <tr>
                <th>ID</th>
                <th>Arquivo</th>
                <th>Origem (Dispositivo)</th>
                <th>Destino (Impressora/PC)</th>
                <th>Status</th>
              </tr>
            </thead>
            <tbody>
              <?php foreach (array_reverse(array_slice($jobs, -15)) as $job): ?>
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

    <!-- Envio Remoto -->
    <div>
      <div class="card">
        <h2>Envio Remoto para Qualquer Sala</h2>
        <form action="api/imprimir.php" method="POST" enctype="multipart/form-data">
          <div class="form-group">
            <label for="printer">Impressora / Sala de Destino:</label>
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
            <label for="sender">Seu Nome / Dispositivo:</label>
            <input type="text" name="device_sender" id="sender" class="form-control" placeholder="Ex: Kaio (Celular)" required>
          </div>
          <div class="form-group">
            <label for="file">Documento (PDF ou Imagem):</label>
            <input type="file" name="file" id="file" class="form-control" required>
          </div>
          <button type="submit" class="btn" style="width: 100%;">Enviar para Impressão</button>
        </form>
      </div>

      <div class="card">
        <h2>Integração com o Servidor Rust</h2>
        <p style="font-size: 13px; color: var(--text-muted); line-height: 1.5;">
          Para conectar o aplicativo do seu computador ou celular neste servidor remoto, defina a URL no aplicativo móvel ou desktop como:
        </p>
        <code style="display:block; background: #F3F4F6; padding: 10px; border-radius: 6px; font-size: 12px; word-break: break-all;">
          <?= (isset($_SERVER['HTTPS']) ? 'https://' : 'http://') . $_SERVER['HTTP_HOST'] . dirname($_SERVER['PHP_SELF']) ?>
        </code>
      </div>
    </div>
  </div>
</body>
</html>
