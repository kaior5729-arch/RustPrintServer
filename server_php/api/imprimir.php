<?php
/**
 * API para Recebimento de Impressões e Despacho para Nós Remotos
 */

header('Content-Type: application/json; charset=utf-8');

$jobsFile = __DIR__ . '/../data/jobs.json';
$uploadDir = __DIR__ . '/../uploads/';

if (!is_dir($uploadDir)) mkdir($uploadDir, 0777, true);
if (!file_exists($jobsFile)) file_put_contents($jobsFile, json_encode([]));

if ($_SERVER['REQUEST_METHOD'] === 'POST') {
    if (!isset($_FILES['file']) || $_FILES['file']['error'] !== UPLOAD_ERR_OK) {
        http_response_code(400);
        echo json_encode(['success' => false, 'message' => 'Nenhum arquivo enviado']);
        exit;
    }

    $target = $_POST['target_node'] ?? '';
    $sender = $_POST['device_sender'] ?? 'Desconhecido';
    $origName = basename($_FILES['file']['name']);
    $jobId = uniqid();
    $savedPath = $uploadDir . $jobId . '_' . $origName;

    if (move_uploaded_file($_FILES['file']['tmp_name'], $savedPath)) {
        $jobs = json_decode(file_get_contents($jobsFile), true) ?: [];
        $jobs[] = [
            'id' => $jobId,
            'filename' => $origName,
            'file_path' => $savedPath,
            'sender' => $sender,
            'target_printer' => $target,
            'status' => 'PENDENTE',
            'created_at' => date('Y-m-d H:i:s')
        ];
        file_put_contents($jobsFile, json_encode($jobs, JSON_PRETTY_PRINT));

        echo json_encode([
            'success' => true,
            'message' => 'Documento recebido pelo servidor dedicado com sucesso!',
            'job_id' => $jobId
        ]);
        exit;
    } else {
        http_response_code(500);
        echo json_encode(['success' => false, 'message' => 'Falha ao salvar arquivo no servidor']);
        exit;
    }
}

if ($_SERVER['REQUEST_METHOD'] === 'GET') {
    $jobs = json_decode(file_get_contents($jobsFile), true) ?: [];
    echo json_encode(['success' => true, 'queue' => $jobs]);
    exit;
}
