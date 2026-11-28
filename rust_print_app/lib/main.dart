import 'dart:convert';
import 'dart:io';
import 'package:flutter/material.dart';
import 'package:http/http.dart' as http;
import 'package:file_picker/file_picker.dart';
import 'package:shared_preferences/shared_preferences.dart';

void main() {
  runApp(const RustPrintApp());
}

class RustPrintApp extends StatelessWidget {
  const RustPrintApp({super.key});

  @override
  Widget build(BuildContext context) {
    const Color primaryColor = Color(0xFFCE5A24);
    const Color darkGraphite = Color(0xFF25282D);
    const Color lightBg = Color(0xFFF4F5F6);

    return MaterialApp(
      title: 'Rust Print Server',
      debugShowCheckedModeBanner: false,
      theme: ThemeData(
        useMaterial3: true,
        scaffoldBackgroundColor: lightBg,
        colorScheme: ColorScheme.fromSeed(
          seedColor: primaryColor,
          primary: primaryColor,
          secondary: const Color(0xFFF07832),
          surface: Colors.white,
        ),
        appBarTheme: const AppBarTheme(
          backgroundColor: darkGraphite,
          foregroundColor: Colors.white,
          elevation: 0,
          centerTitle: true,
        ),
        elevatedButtonTheme: ElevatedButtonThemeData(
          style: ElevatedButton.styleFrom(
            backgroundColor: primaryColor,
            foregroundColor: Colors.white,
            padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 14),
            shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(10)),
            textStyle: const TextStyle(fontWeight: FontWeight.bold, fontSize: 16),
          ),
        ),
      ),
      home: const MainPrintScreen(),
    );
  }
}

class MainPrintScreen extends StatefulWidget {
  const MainPrintScreen({super.key});

  @override
  State<MainPrintScreen> createState() => _MainPrintScreenState();
}

class _MainPrintScreenState extends State<MainPrintScreen> {
  final TextEditingController _serverController = TextEditingController(text: 'http://192.168.137.1:8080');
  
  bool _isLoading = false;
  bool _isConnected = false;
  String _printerName = 'Desconhecida';
  String _printerStatus = 'OFFLINE';
  bool _isMock = false;
  int _queueCount = 0;
  List<dynamic> _queueItems = [];

  File? _selectedFile;
  String? _selectedFileName;
  int _selectedFileSize = 0;

  @override
  void initState() {
    super.initState();
    _loadSavedServer();
  }

  Future<void> _loadSavedServer() async {
    final prefs = await SharedPreferences.getInstance();
    final saved = prefs.getString('server_url');
    if (saved != null && saved.isNotEmpty) {
      _serverController.text = saved;
    }
    _checkServerStatus();

    // Exibe o tutorial na primeira vez que o usuário abre o aplicativo
    if (!prefs.containsKey('tutorial_shown')) {
      Future.delayed(const Duration(milliseconds: 600), () {
        if (mounted) _showOnboardingTutorial();
      });
      await prefs.setBool('tutorial_shown', true);
    }
  }

  void _showOnboardingTutorial() {
    showDialog(
      context: context,
      builder: (ctx) => AlertDialog(
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(16)),
        title: Row(
          children: const [
            Icon(Icons.help_outline, color: Color(0xFFCE5A24)),
            SizedBox(width: 8),
            Text('Como Usar', style: TextStyle(fontWeight: FontWeight.bold, fontSize: 18)),
          ],
        ),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            _buildTutorialStep(
              number: '1',
              title: 'Conecte ao Wi-Fi',
              desc: 'Conecte seu celular na mesma rede Wi-Fi do computador ou no Hotspot.',
              icon: Icons.wifi,
            ),
            const SizedBox(height: 14),
            _buildTutorialStep(
              number: '2',
              title: 'Escolha o Arquivo',
              desc: 'Selecione um PDF ou foto tocando no botão "Escolher Arquivo".',
              icon: Icons.upload_file,
            ),
            const SizedBox(height: 14),
            _buildTutorialStep(
              number: '3',
              title: 'Pronto, Imprimir!',
              desc: 'Toque em Imprimir e o documento será enviado direto para a impressora.',
              icon: Icons.print,
            ),
          ],
        ),
        actions: [
          ElevatedButton(
            onPressed: () => Navigator.pop(ctx),
            style: ElevatedButton.styleFrom(
              backgroundColor: const Color(0xFFCE5A24),
              foregroundColor: Colors.white,
              shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(8)),
            ),
            child: const Text('Entendi, Vamos Imprimir!'),
          )
        ],
      ),
    );
  }

  Widget _buildTutorialStep({
    required String number,
    required String title,
    required String desc,
    required IconData icon,
  }) {
    return Container(
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: const Color(0xFFF9FAFB),
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: Colors.grey.shade200),
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          CircleAvatar(
            radius: 15,
            backgroundColor: const Color(0xFFCE5A24),
            child: Text(number, style: const TextStyle(color: Colors.white, fontSize: 13, fontWeight: FontWeight.bold)),
          ),
          const SizedBox(width: 12),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    Icon(icon, size: 16, color: const Color(0xFFCE5A24)),
                    const SizedBox(width: 6),
                    Text(title, style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 14)),
                  ],
                ),
                const SizedBox(height: 3),
                Text(desc, style: const TextStyle(color: Color(0xFF5F6670), fontSize: 12, height: 1.35)),
              ],
            ),
          ),
        ],
      ),
    );
  }

  Future<void> _saveServerUrl(String url) async {
    final prefs = await SharedPreferences.getInstance();
    await prefs.setString('server_url', url);
  }

  String _cleanUrl(String url) {
    var u = url.trim();
    if (!u.startsWith('http://') && !u.startsWith('https://')) {
      u = 'http://$u';
    }
    if (u.endsWith('/')) {
      u = u.substring(0, u.length - 1);
    }
    return u;
  }

  Future<void> _autoDiscoverServer() async {
    setState(() => _isLoading = true);
    final candidates = [
      _cleanUrl(_serverController.text),
      'http://192.168.18.28:8080',   // Wi-Fi Doméstico (IP do computador)
      'http://192.168.137.1:8080',  // Mobile Hotspot
      'http://192.168.1.100:8080',
      'http://192.168.0.100:8080',
    ];

    for (final cand in candidates) {
      try {
        final res = await http.get(Uri.parse('$cand/api/status')).timeout(const Duration(milliseconds: 1500));
        if (res.statusCode == 200) {
          final data = jsonDecode(res.body);
          if (data['server'] != null) {
            _serverController.text = cand;
            _saveServerUrl(cand);
            setState(() {
              _isConnected = true;
              _printerName = data['printer']?['name'] ?? 'Padrão';
              _printerStatus = data['printer']?['status'] ?? 'UNKNOWN';
              _isMock = data['printer']?['mock'] ?? false;
            });
            _fetchQueue(cand);
            _showToast('Conectado automaticamente em $cand!');
            setState(() => _isLoading = false);
            return;
          }
        }
      } catch (_) {}
    }

    setState(() => _isLoading = false);
    _showToast('Não foi possível autolocalizar o servidor na rede Wi-Fi.', isError: true);
  }

  Future<void> _checkServerStatus() async {
    final baseUrl = _cleanUrl(_serverController.text);
    _saveServerUrl(baseUrl);
    
    setState(() => _isLoading = true);

    try {
      final res = await http.get(Uri.parse('$baseUrl/api/status')).timeout(const Duration(seconds: 4));
      if (res.statusCode == 200) {
        final data = jsonDecode(res.body);
        setState(() {
          _isConnected = true;
          _printerName = data['printer']?['name'] ?? 'Padrão';
          _printerStatus = data['printer']?['status'] ?? 'UNKNOWN';
          _isMock = data['printer']?['mock'] ?? false;
        });
        _fetchQueue(baseUrl);
      } else {
        setState(() => _isConnected = false);
      }
    } catch (_) {
      setState(() => _isConnected = false);
    } finally {
      setState(() => _isLoading = false);
    }
  }

  Future<void> _fetchQueue(String baseUrl) async {
    try {
      final res = await http.get(Uri.parse('$baseUrl/api/fila')).timeout(const Duration(seconds: 4));
      if (res.statusCode == 200) {
        final data = jsonDecode(res.body);
        setState(() {
          _queueCount = data['total'] ?? 0;
          _queueItems = data['queue'] ?? [];
        });
      }
    } catch (_) {}
  }

  Future<void> _pickFile() async {
    try {
      final result = await FilePicker.platform.pickFiles(
        type: FileType.custom,
        allowedExtensions: ['pdf', 'png', 'jpg', 'jpeg'],
      );

      if (result != null && result.files.single.path != null) {
        final f = File(result.files.single.path!);
        setState(() {
          _selectedFile = f;
          _selectedFileName = result.files.single.name;
          _selectedFileSize = f.lengthSync();
        });
      }
    } catch (e) {
      _showToast('Erro ao selecionar arquivo: $e', isError: true);
    }
  }

  Future<void> _uploadAndPrint() async {
    if (_selectedFile == null) {
      _showToast('Selecione um documento primeiro!', isError: true);
      return;
    }

    final baseUrl = _cleanUrl(_serverController.text);
    setState(() => _isLoading = true);

    try {
      final req = http.MultipartRequest('POST', Uri.parse('$baseUrl/api/imprimir'));
      req.files.add(await http.MultipartFile.fromPath('file', _selectedFile!.path));
      req.fields['last_modified'] = DateTime.now().millisecondsSinceEpoch.toString();

      final streamedRes = await req.send().timeout(const Duration(seconds: 25));
      final res = await http.Response.fromStream(streamedRes);

      if (res.statusCode == 200) {
        final data = jsonDecode(res.body);
        _showToast(data['message'] ?? 'Documento enviado com sucesso!');
        setState(() {
          _selectedFile = null;
          _selectedFileName = null;
        });
        _fetchQueue(baseUrl);
      } else {
        final data = jsonDecode(res.body);
        _showToast(data['message'] ?? 'Erro no servidor.', isError: true);
      }
    } catch (e) {
      _showToast('Falha na conexão: $e', isError: true);
    } finally {
      setState(() => _isLoading = false);
    }
  }

  void _showToast(String msg, {bool isError = false}) {
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(
        content: Text(msg),
        backgroundColor: isError ? Colors.red.shade700 : const Color(0xFF2E7D32),
        duration: const Duration(seconds: 3),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: const Text('Rust Print Server', style: TextStyle(fontWeight: FontWeight.bold)),
        actions: [
          IconButton(
            icon: const Icon(Icons.help_outline),
            onPressed: _showOnboardingTutorial,
            tooltip: 'Tutorial / Ajuda',
          ),
          IconButton(
            icon: const Icon(Icons.radar),
            onPressed: _autoDiscoverServer,
            tooltip: 'Buscar Servidor na Rede Wi-Fi',
          ),
          IconButton(
            icon: const Icon(Icons.refresh),
            onPressed: _checkServerStatus,
            tooltip: 'Atualizar Conexão',
          )
        ],
      ),
      body: RefreshIndicator(
        onRefresh: _checkServerStatus,
        child: ListView(
          padding: const EdgeInsets.all(16),
          children: [
            // Card de Conexão
            Card(
              elevation: 2,
              shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(12)),
              child: Padding(
                padding: const EdgeInsets.all(16),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      children: [
                        Icon(
                          _isConnected ? Icons.wifi : Icons.wifi_off,
                          color: _isConnected ? Colors.green : Colors.red,
                        ),
                        const SizedBox(width: 8),
                        Text(
                          _isConnected ? 'Conectado ao Servidor' : 'Desconectado',
                          style: TextStyle(
                            fontWeight: FontWeight.bold,
                            fontSize: 16,
                            color: _isConnected ? Colors.green.shade800 : Colors.red.shade800,
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 12),
                    TextField(
                      controller: _serverController,
                      decoration: InputDecoration(
                        labelText: 'Endereço do Servidor / Wi-Fi',
                        hintText: 'http://192.168.137.1:8080',
                        border: OutlineInputBorder(borderRadius: BorderRadius.circular(8)),
                        suffixIcon: IconButton(
                          icon: const Icon(Icons.check_circle, color: Color(0xFFCE5A24)),
                          onPressed: _checkServerStatus,
                        ),
                      ),
                      keyboardType: TextInputType.url,
                    ),
                  ],
                ),
              ),
            ),
            const SizedBox(height: 12),

            // Card da Impressora
            Card(
              elevation: 2,
              shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(12)),
              child: Padding(
                padding: const EdgeInsets.all(16),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    const Text('Status da Impressora', style: TextStyle(fontSize: 16, fontWeight: FontWeight.bold)),
                    const Divider(height: 20),
                    Row(
                      mainAxisAlignment: MainAxisAlignment.spaceBetween,
                      children: [
                        const Text('Impressora:'),
                        Text(_printerName, style: const TextStyle(fontWeight: FontWeight.w600)),
                      ],
                    ),
                    const SizedBox(height: 8),
                    Row(
                      mainAxisAlignment: MainAxisAlignment.spaceBetween,
                      children: [
                        const Text('Estado:'),
                        Container(
                          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
                          decoration: BoxDecoration(
                            color: _printerStatus == 'ONLINE' ? Colors.green.shade100 : Colors.red.shade100,
                            borderRadius: BorderRadius.circular(6),
                          ),
                          child: Text(
                            _printerStatus,
                            style: TextStyle(
                              color: _printerStatus == 'ONLINE' ? Colors.green.shade900 : Colors.red.shade900,
                              fontWeight: FontWeight.bold,
                            ),
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 8),
                    Row(
                      mainAxisAlignment: MainAxisAlignment.spaceBetween,
                      children: [
                        const Text('Modo:'),
                        Text(
                          _isMock ? 'MOCK (Simulado)' : 'REAL (Físico)',
                          style: TextStyle(
                            color: _isMock ? Colors.orange.shade900 : Colors.blue.shade900,
                            fontWeight: FontWeight.bold,
                          ),
                        ),
                      ],
                    ),
                  ],
                ),
              ),
            ),
            const SizedBox(height: 16),

            // Área de Seleção de Arquivo e Envio
            Card(
              elevation: 3,
              shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(12)),
              child: Padding(
                padding: const EdgeInsets.all(20),
                child: Column(
                  children: [
                    const Icon(Icons.print, size: 52, color: Color(0xFFCE5A24)),
                    const SizedBox(height: 10),
                    const Text(
                      'Enviar Documento para Impressão',
                      style: TextStyle(fontSize: 18, fontWeight: FontWeight.bold),
                      textAlign: TextAlign.center,
                    ),
                    const SizedBox(height: 6),
                    const Text(
                      'Formatos suportados: PDF, PNG, JPG',
                      style: TextStyle(color: Colors.grey, fontSize: 13),
                    ),
                    const SizedBox(height: 16),
                    if (_selectedFileName != null) ...[
                      Container(
                        padding: const EdgeInsets.all(12),
                        decoration: BoxDecoration(
                          color: const Color(0xFFF4F5F6),
                          borderRadius: BorderRadius.circular(8),
                          border: Border.all(color: Colors.grey.shade300),
                        ),
                        child: Row(
                          children: [
                            const Icon(Icons.description, color: Color(0xFFCE5A24)),
                            const SizedBox(width: 10),
                            Expanded(
                              child: Column(
                                crossAxisAlignment: CrossAxisAlignment.start,
                                children: [
                                  Text(
                                    _selectedFileName!,
                                    style: const TextStyle(fontWeight: FontWeight.bold),
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                  ),
                                  Text(
                                    '${(_selectedFileSize / 1024).toStringAsFixed(1)} KB',
                                    style: const TextStyle(color: Colors.grey, fontSize: 12),
                                  ),
                                ],
                              ),
                            ),
                            IconButton(
                              icon: const Icon(Icons.close, color: Colors.grey),
                              onPressed: () => setState(() {
                                _selectedFile = null;
                                _selectedFileName = null;
                              }),
                            ),
                          ],
                        ),
                      ),
                      const SizedBox(height: 16),
                    ],
                    Row(
                      children: [
                        Expanded(
                          child: OutlinedButton.icon(
                            icon: const Icon(Icons.file_upload_outlined),
                            label: Text(_selectedFileName == null ? 'Escolher Arquivo' : 'Trocar'),
                            onPressed: _pickFile,
                            style: OutlinedButton.styleFrom(
                              padding: const EdgeInsets.symmetric(vertical: 14),
                              side: const BorderSide(color: Color(0xFFCE5A24)),
                              foregroundColor: const Color(0xFFCE5A24),
                              shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(8)),
                            ),
                          ),
                        ),
                        if (_selectedFileName != null) ...[
                          const SizedBox(width: 12),
                          Expanded(
                            child: ElevatedButton.icon(
                              icon: _isLoading
                                  ? const SizedBox(
                                      width: 18,
                                      height: 18,
                                      child: CircularProgressIndicator(color: Colors.white, strokeWidth: 2),
                                    )
                                  : const Icon(Icons.send),
                              label: const Text('Imprimir'),
                              onPressed: _isLoading ? null : _uploadAndPrint,
                            ),
                          ),
                        ],
                      ],
                    ),
                  ],
                ),
              ),
            ),
            const SizedBox(height: 16),

            // Fila de Impressão
            Card(
              elevation: 2,
              shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(12)),
              child: Padding(
                padding: const EdgeInsets.all(16),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      mainAxisAlignment: MainAxisAlignment.spaceBetween,
                      children: [
                        const Text('Fila de Impressão', style: TextStyle(fontSize: 16, fontWeight: FontWeight.bold)),
                        Container(
                          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
                          decoration: BoxDecoration(color: Colors.grey.shade200, borderRadius: BorderRadius.circular(10)),
                          child: Text('$_queueCount item(ns)', style: const TextStyle(fontSize: 12)),
                        ),
                      ],
                    ),
                    const Divider(height: 20),
                    if (_queueItems.isEmpty)
                      const Center(
                        child: Padding(
                          padding: EdgeInsets.symmetric(vertical: 16),
                          child: Text('Nenhum trabalho na fila.', style: TextStyle(color: Colors.grey)),
                        ),
                      )
                    else
                      ..._queueItems.map((item) {
                        final status = item['status'] ?? 'QUEUED';
                        Color badgeColor = Colors.orange;
                        if (status == 'COMPLETED') badgeColor = Colors.green;
                        if (status == 'ERROR') badgeColor = Colors.red;

                        return ListTile(
                          contentPadding: EdgeInsets.zero,
                          leading: const Icon(Icons.insert_drive_file_outlined),
                          title: Text(item['filename'] ?? 'Sem nome', maxLines: 1, overflow: TextOverflow.ellipsis),
                          subtitle: Text(item['submitted_at'] ?? ''),
                          trailing: Container(
                            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
                            decoration: BoxDecoration(
                              color: badgeColor.withOpacity(0.15),
                              borderRadius: BorderRadius.circular(6),
                            ),
                            child: Text(
                              status,
                              style: TextStyle(color: badgeColor, fontWeight: FontWeight.bold, fontSize: 11),
                            ),
                          ),
                        );
                      }),
                  ],
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}
