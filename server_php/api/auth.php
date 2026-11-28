<?php
/**
 * API REST para Autenticação, Criação de Contas e Comunidades
 */

header('Content-Type: application/json; charset=utf-8');

$usersFile = __DIR__ . '/../data/users.json';
$communitiesFile = __DIR__ . '/../data/communities.json';

if (!file_exists($usersFile)) file_put_contents($usersFile, json_encode([]));
if (!file_exists($communitiesFile)) file_put_contents($communitiesFile, json_encode([
    'default' => [
        'id' => 'default',
        'name' => 'Comunidade Principal (Aberta)',
        'code' => 'PRINT123',
        'owner' => 'admin@rustprint.com'
    ]
]));

$users = json_decode(file_get_contents($usersFile), true) ?: [];
$communities = json_decode(file_get_contents($communitiesFile), true) ?: [];

$action = $_GET['action'] ?? '';
$raw = file_get_contents('php://input');
$payload = json_decode($raw, true) ?: $_POST;

if ($action === 'register') {
    $email = strtolower(trim($payload['email'] ?? ''));
    $password = $payload['password'] ?? '';
    $name = trim($payload['name'] ?? 'Usuário');
    $communityCode = trim($payload['community_code'] ?? 'PRINT123');

    if (empty($email) || strlen($password) < 4) {
        http_response_code(400);
        echo json_encode(['success' => false, 'message' => 'E-mail ou senha inválidos (mínimo 4 caracteres).']);
        exit;
    }

    if (isset($users[$email])) {
        http_response_code(400);
        echo json_encode(['success' => false, 'message' => 'Este e-mail já está cadastrado.']);
        exit;
    }

    $token = bin2hex(random_bytes(16));
    $users[$email] = [
        'email' => $email,
        'name' => $name,
        'password_hash' => password_hash($password, PASSWORD_DEFAULT),
        'community_code' => $communityCode,
        'token' => $token,
        'created_at' => date('Y-m-d H:i:s')
    ];

    file_put_contents($usersFile, json_encode($users, JSON_PRETTY_PRINT));

    echo json_encode([
        'success' => true,
        'message' => 'Conta criada com sucesso na comunidade!',
        'user' => [
            'email' => $email,
            'name' => $name,
            'community_code' => $communityCode,
            'token' => $token
        ]
    ]);
    exit;
}

if ($action === 'login') {
    $email = strtolower(trim($payload['email'] ?? ''));
    $password = $payload['password'] ?? '';

    if (!isset($users[$email]) || !password_verify($password, $users[$email]['password_hash'])) {
        http_response_code(401);
        echo json_encode(['success' => false, 'message' => 'E-mail ou senha incorretos.']);
        exit;
    }

    $token = bin2hex(random_bytes(16));
    $users[$email]['token'] = $token;
    file_put_contents($usersFile, json_encode($users, JSON_PRETTY_PRINT));

    echo json_encode([
        'success' => true,
        'message' => 'Login efetuado com sucesso!',
        'user' => [
            'email' => $email,
            'name' => $users[$email]['name'],
            'community_code' => $users[$email]['community_code'],
            'token' => $token
        ]
    ]);
    exit;
}

if ($action === 'communities') {
    echo json_encode(['success' => true, 'communities' => array_values($communities)]);
    exit;
}

http_response_code(400);
echo json_encode(['success' => false, 'message' => 'Ação inválida.']);
