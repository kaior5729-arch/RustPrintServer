<?php
/**
 * API para Registro de Nós (PCs das Salas com Servidor Rust)
 */

header('Content-Type: application/json; charset=utf-8');

$dataFile = __DIR__ . '/../data/nodes.json';
if (!file_exists($dataFile)) file_put_contents($dataFile, json_encode([]));

$method = $_SERVER['REQUEST_METHOD'];

if ($method === 'POST') {
    $raw = file_get_contents('php://input');
    $payload = json_decode($raw, true);

    if (!$payload || empty($payload['node_id'])) {
        http_response_code(400);
        echo json_encode(['success' => false, 'message' => 'Payload inválido']);
        exit;
    }

    $nodes = json_decode(file_get_contents($dataFile), true) ?: [];

    $nodeId = $payload['node_id'];
    $nodes[$nodeId] = [
        'id' => $nodeId,
        'name' => $payload['node_name'] ?? 'PC-Sala',
        'ip' => $_SERVER['REMOTE_ADDR'] ?? '127.0.0.1',
        'http_addr' => $payload['http_addr'] ?? '',
        'printers' => $payload['printers'] ?? [],
        'last_seen' => time()
    ];

    file_put_contents($dataFile, json_encode($nodes, JSON_PRETTY_PRINT));
    echo json_encode(['success' => true, 'message' => 'Nó registrado com sucesso na malha']);
    exit;
}

if ($method === 'GET') {
    $nodes = json_decode(file_get_contents($dataFile), true) ?: [];
    echo json_encode(array_values($nodes));
    exit;
}
