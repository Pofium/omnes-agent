// Debug-only loopback HTTP test bridge for E2E automation (SPEC-omnes-roadmap-v1 Module 1).
// Strictly opt-in via `--dart-define=OMNES_TEST_BRIDGE=true` and bound only to 127.0.0.1.

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';

import '../../theme/desktop_theme.dart';
import '../../utils/desktop_i18n.dart';

const bool kEnableOmnesTestBridge =
    bool.fromEnvironment('OMNES_TEST_BRIDGE', defaultValue: false);
const int kOmnesTestBridgePort =
    int.fromEnvironment('OMNES_TEST_BRIDGE_PORT', defaultValue: 42699);
const String kOmnesTestBridgeToken =
    String.fromEnvironment('OMNES_TEST_BRIDGE_TOKEN', defaultValue: '');

/// Loopback control & inspection server embedded in Desktop builds for E2E agents.
class OmnesTestBridge {
  OmnesTestBridge._();

  static final OmnesTestBridge instance = OmnesTestBridge._();

  /// RepaintBoundary key wrapping the root app for PNG screenshot capture.
  static final GlobalKey rootRepaintKey = GlobalKey(debugLabel: 'omnes.root.repaint');

  HttpServer? _server;
  int _pointerId = 1;
  final List<String> _capturedErrors = <String>[];

  bool get isRunning => _server != null;
  int? get boundPort => _server?.port;

  /// Start the loopback HTTP server if [kEnableOmnesTestBridge] is enabled.
  Future<void> start({int? port, String? token}) async {
    if (!kEnableOmnesTestBridge || _server != null) return;

    final previousOnError = FlutterError.onError;
    FlutterError.onError = (FlutterErrorDetails details) {
      _capturedErrors.add(details.exceptionAsString());
      if (_capturedErrors.length > 200) {
        _capturedErrors.removeAt(0);
      }
      previousOnError?.call(details);
    };

    final targetPort = port ??
        int.tryParse(Platform.environment['OMNES_TEST_BRIDGE_PORT'] ?? '') ??
        kOmnesTestBridgePort;
    final expectedToken = token ??
        Platform.environment['OMNES_TEST_BRIDGE_TOKEN'] ??
        kOmnesTestBridgeToken;

    _server = await HttpServer.bind(InternetAddress.loopbackIPv4, targetPort);
    _server!.listen((HttpRequest request) async {
      await _handleRequest(request, expectedToken);
    });
  }

  /// Stop the loopback server cleanly.
  Future<void> stop() async {
    await _server?.close(force: true);
    _server = null;
  }

  Future<void> _handleRequest(HttpRequest req, String expectedToken) async {
    if (expectedToken.isNotEmpty) {
      final provided = req.headers.value('x-omnes-test-token') ?? '';
      if (provided != expectedToken) {
        await _sendJson(req, HttpStatus.unauthorized, {'ok': false, 'error': 'unauthorized'});
        return;
      }
    }

    try {
      final path = req.uri.path;
      if (req.method == 'GET' && path == '/health') {
        await _sendJson(req, HttpStatus.ok, {
          'ok': true,
          'theme': DesktopThemeController.to.isDarkMode.value ? 'dark' : 'light',
          'language': DesktopI18n.currentLanguage.value,
          'error_count': _capturedErrors.length,
        });
        return;
      }

      if (req.method == 'GET' && path == '/errors') {
        await _sendJson(req, HttpStatus.ok, {
          'ok': true,
          'errors': List<String>.from(_capturedErrors),
        });
        return;
      }

      if (req.method == 'GET' && path == '/widgets') {
        final filterKey = req.uri.queryParameters['key'];
        final widgets = _collectWidgets(filterKey: filterKey);
        await _sendJson(req, HttpStatus.ok, {
          'ok': true,
          'theme': DesktopThemeController.to.isDarkMode.value ? 'dark' : 'light',
          'count': widgets.length,
          'widgets': widgets,
        });
        return;
      }

      if (req.method == 'POST' && path == '/set_theme') {
        final body = await _readJsonBody(req);
        final mode = (body['mode'] as String? ?? '').toLowerCase();
        if (mode != 'light' && mode != 'dark') {
          await _sendJson(req, HttpStatus.badRequest, {'ok': false, 'error': 'mode must be light or dark'});
          return;
        }
        DesktopThemeController.to.setDarkMode(mode == 'dark');
        await _pumpFrame();
        await _sendJson(req, HttpStatus.ok, {'ok': true, 'theme': mode});
        return;
      }

      if (req.method == 'POST' && path == '/tap') {
        final body = await _readJsonBody(req);
        final key = body['key'] as String?;
        final text = body['text'] as String?;
        final target = _findRenderBox(key: key, text: text);
        if (target == null) {
          await _sendJson(req, HttpStatus.notFound, {
            'ok': false,
            'error': 'widget not found',
            'key': key,
            'text': text,
          });
          return;
        }
        final center = target.localToGlobal(target.size.center(Offset.zero));
        await _dispatchTap(center);
        await _sendJson(req, HttpStatus.ok, {
          'ok': true,
          'x': center.dx,
          'y': center.dy,
        });
        return;
      }

      if (req.method == 'POST' && path == '/type') {
        final body = await _readJsonBody(req);
        final key = body['key'] as String?;
        final text = body['text'] as String? ?? '';
        final editable = _findEditableText(key: key);
        if (editable == null) {
          await _sendJson(req, HttpStatus.notFound, {'ok': false, 'error': 'editable text not found'});
          return;
        }
        editable.controller.value = TextEditingValue(
          text: text,
          selection: TextSelection.collapsed(offset: text.length),
        );
        await _pumpFrame();
        await _sendJson(req, HttpStatus.ok, {'ok': true, 'length': text.length});
        return;
      }

      if (req.method == 'POST' && path == '/screenshot') {
        final body = await _readJsonBody(req);
        final outputPath = body['output_path'] as String?;
        final bytes = await _capturePng();
        if (bytes == null) {
          await _sendJson(req, HttpStatus.internalServerError, {'ok': false, 'error': 'capture failed'});
          return;
        }
        if (outputPath != null && outputPath.isNotEmpty) {
          final file = File(outputPath);
          await file.parent.create(recursive: true);
          await file.writeAsBytes(bytes, flush: true);
          await _sendJson(req, HttpStatus.ok, {
            'ok': true,
            'path': file.path,
            'bytes': bytes.length,
          });
        } else {
          await _sendJson(req, HttpStatus.ok, {
            'ok': true,
            'bytes': bytes.length,
            'png_base64': base64Encode(bytes),
          });
        }
        return;
      }

      await _sendJson(req, HttpStatus.notFound, {'ok': false, 'error': 'unknown endpoint'});
    } catch (e) {
      await _sendJson(req, HttpStatus.internalServerError, {'ok': false, 'error': e.toString()});
    }
  }

  Future<Map<String, dynamic>> _readJsonBody(HttpRequest req) async {
    final raw = await utf8.decoder.bind(req).join();
    if (raw.trim().isEmpty) return <String, dynamic>{};
    final decoded = jsonDecode(raw);
    return decoded is Map<String, dynamic> ? decoded : <String, dynamic>{};
  }

  Future<void> _sendJson(HttpRequest req, int status, Map<String, dynamic> payload) async {
    req.response.statusCode = status;
    req.response.headers.contentType = ContentType.json;
    req.response.write(jsonEncode(payload));
    await req.response.close();
  }

  Future<void> _pumpFrame() async {
    final completer = Completer<void>();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!completer.isCompleted) completer.complete();
    });
    WidgetsBinding.instance.scheduleFrame();
    await completer.future.timeout(const Duration(milliseconds: 250), onTimeout: () {});
  }

  Future<void> _dispatchTap(Offset position) async {
    final id = _pointerId++;
    GestureBinding.instance.handlePointerEvent(
      PointerDownEvent(pointer: id, position: position),
    );
    await Future<void>.delayed(const Duration(milliseconds: 30));
    GestureBinding.instance.handlePointerEvent(
      PointerUpEvent(pointer: id, position: position),
    );
    await _pumpFrame();
  }

  Future<List<int>?> _capturePng() async {
    final boundary = rootRepaintKey.currentContext?.findRenderObject() as RenderRepaintBoundary?;
    if (boundary == null) return null;
    final image = await boundary.toImage(pixelRatio: 1.0);
    final byteData = await image.toByteData(format: ui.ImageByteFormat.png);
    return byteData?.buffer.asUint8List();
  }

  List<Map<String, dynamic>> _collectWidgets({String? filterKey}) {
    final results = <Map<String, dynamic>>[];
    final root = WidgetsBinding.instance.rootElement;
    if (root == null) return results;

    void visit(Element el) {
      final widget = el.widget;
      final key = widget.key;
      final keyStr = key is ValueKey<String> ? key.value : null;
      final isText = widget is Text && widget.data != null && widget.data!.trim().isNotEmpty;

      if (keyStr != null || (filterKey == null && isText)) {
        if (filterKey == null || keyStr == filterKey) {
          final ro = el.renderObject;
          if (ro is RenderBox && ro.hasSize && ro.attached) {
            final topLeft = ro.localToGlobal(Offset.zero);
            final entry = <String, dynamic>{
              if (keyStr != null) 'key': keyStr,
              'type': widget.runtimeType.toString(),
              'x': double.parse(topLeft.dx.toStringAsFixed(1)),
              'y': double.parse(topLeft.dy.toStringAsFixed(1)),
              'width': double.parse(ro.size.width.toStringAsFixed(1)),
              'height': double.parse(ro.size.height.toStringAsFixed(1)),
            };
            if (isText) {
              entry['text'] = widget.data;
              final color = widget.style?.color;
              if (color != null) {
                entry['color'] = '#${color.value.toRadixString(16).padLeft(8, '0').toUpperCase()}';
              }
            }
            results.add(entry);
          }
        }
      }
      el.visitChildren(visit);
    }

    visit(root);
    return results;
  }

  RenderBox? _findRenderBox({String? key, String? text}) {
    final root = WidgetsBinding.instance.rootElement;
    if (root == null) return null;
    RenderBox? found;

    void visit(Element el) {
      if (found != null) return;
      final widget = el.widget;
      final keyMatch = key != null && widget.key is ValueKey<String> && (widget.key as ValueKey<String>).value == key;
      final textMatch = text != null && widget is Text && widget.data == text;
      if (keyMatch || textMatch) {
        final ro = el.renderObject;
        if (ro is RenderBox && ro.hasSize && ro.attached) {
          found = ro;
          return;
        }
      }
      el.visitChildren(visit);
    }

    visit(root);
    return found;
  }

  EditableText? _findEditableText({String? key}) {
    final root = WidgetsBinding.instance.rootElement;
    if (root == null) return null;
    EditableText? found;

    void findInside(Element el) {
      if (found != null) return;
      if (el.widget is EditableText) {
        found = el.widget as EditableText;
        return;
      }
      el.visitChildren(findInside);
    }

    if (key == null) {
      findInside(root);
      return found;
    }

    void visit(Element el) {
      if (found != null) return;
      if (el.widget.key is ValueKey<String> && (el.widget.key as ValueKey<String>).value == key) {
        findInside(el);
        return;
      }
      el.visitChildren(visit);
    }

    visit(root);
    return found;
  }
}
