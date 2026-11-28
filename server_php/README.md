# Servidor Central Dedicado (PHP) — Rust Print Server

Este módulo permite subir um servidor em qualquer hospedagem PHP compartilhada simples e barata (ex: Hostinger, Locaweb, cPanel, VPS com Apache/Nginx) para conectar múltiplos computadores de salas diferentes sem precisar abrir portas em roteadores.

---

## 🚀 Como Colocar no Ar

1. Copie todo o conteúdo da pasta `server_php` para a pasta pública do seu servidor (ex: `public_html/` ou `www/`).
2. Acesse pelo navegador: `https://seu-dominio.com/`
3. Você verá o painel de controle com todos os PCs conectados e as impressoras de cada sala em tempo real!

---

## 🌐 Endpoints da API

- `GET /` — Painel Web Administrativo Completo.
- `GET /api/nodes.php` — Lista computadores e impressoras disponíveis na empresa.
- `POST /api/nodes.php` — Registro periódico dos computadores Windows rodando o Rust Print Server.
- `POST /api/imprimir.php` — Recebe arquivos do celular ou outro computador para imprimir em qualquer sala.
