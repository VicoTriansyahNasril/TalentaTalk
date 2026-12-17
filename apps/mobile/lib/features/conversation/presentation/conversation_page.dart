import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../../../core/realtime/realtime_client.dart';
import '../../../core/ui/layout.dart';
import '../../practice/presentation/practice_home_page.dart' show LoadError;
import '../../practice/presentation/practice_item_page.dart' show RecorderFactory;
import '../data/conversation_repository.dart';
import '../data/models.dart';
import 'conversation_cubit.dart';
import 'turn_bubble.dart';

/// The chat of one conversation or interview.
class ConversationPage extends StatelessWidget {
  const ConversationPage({super.key, required this.sessionId});

  final String sessionId;

  @override
  Widget build(BuildContext context) => BlocProvider(
    create: (context) => ConversationCubit(
      repository: context.read<ConversationRepository>(),
      recorder: context.read<RecorderFactory>()(),
      sessionId: sessionId,
      events: RealtimeClient.maybeOf(context)?.events,
    )..load(),
    child: const ConversationView(),
  );
}

class ConversationView extends StatelessWidget {
  const ConversationView({super.key});

  Future<void> _end(BuildContext context) async {
    final cubit = context.read<ConversationCubit>();
    final ok = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Akhiri sesi?'),
        content: const Text('Ringkasan dan umpan balik akan dibuat dari jawaban Anda.'),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: const Text('Lanjutkan')),
          FilledButton(onPressed: () => Navigator.pop(context, true), child: const Text('Akhiri')),
        ],
      ),
    );
    if (ok != true || !context.mounted) return;
    if (await cubit.end() && context.mounted) {
      context.pushReplacement('/conversation/${cubit.sessionId}/summary');
    }
  }

  @override
  Widget build(BuildContext context) {
    return BlocConsumer<ConversationCubit, ConversationState>(
      listenWhen: (a, b) => b.message != null && a.message != b.message,
      listener: (context, state) => ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(state.message!))),
      builder: (context, state) {
        final session = state.session;
        final testMode = session?.turns.any((t) => t.isUser && isTestModel(t.modelVersion)) ?? false;
        return Scaffold(
          appBar: AppBar(
            title: Text(session?.summary.title ?? 'Percakapan', overflow: TextOverflow.ellipsis),
            actions: [
              if (testMode)
                MediaQuery.sizeOf(context).width >= 600
                    ? const Padding(padding: EdgeInsets.only(right: 4), child: TestModeChip())
                    : const TestModeIcon(),
              if (session != null && state.active)
                TextButton(
                  key: const Key('conversation-end'),
                  onPressed: state.phase == ChatPhase.ready ? () => _end(context) : null,
                  child: const Text('Akhiri'),
                ),
              if (session != null && !state.active)
                TextButton(
                  key: const Key('conversation-summary'),
                  onPressed: () => context.pushReplacement('/conversation/${session.id}/summary'),
                  child: const Text('Ringkasan'),
                ),
            ],
          ),
          body: switch (state.phase) {
            ChatPhase.loading when session == null => const Center(child: CircularProgressIndicator()),
            ChatPhase.error when session == null => LoadError(
              message: state.message ?? 'Gagal memuat percakapan.',
              onRetry: context.read<ConversationCubit>().load,
            ),
            _ => _Chat(state: state),
          },
        );
      },
    );
  }
}

class _Chat extends StatelessWidget {
  const _Chat({required this.state});
  final ConversationState state;

  @override
  Widget build(BuildContext context) {
    final session = state.session!;
    final messages = ListView(
      key: const Key('conversation-messages'),
      reverse: true,
      padding: const EdgeInsets.all(12),
      children: [
        if (state.waitingForReply && session.turns.lastOrNull?.status != TurnStatus.failed)
          StreamingBubble(text: state.streaming ?? ''),
        for (final turn in session.turns.reversed) TurnBubble(turn: turn),
      ],
    );
    return SafeArea(
      top: false,
      child: LayoutBuilder(
        builder: (context, box) {
          final wide = box.maxWidth >= kTwoPaneBreakpoint;
          final chat = Column(
            children: [
              Expanded(
                child: MaxWidth(maxWidth: kMaxListWidth, child: messages),
              ),
              // With the keyboard open in landscape the composer may need all the height there is.
              ConstrainedBox(
                constraints: BoxConstraints(maxHeight: box.maxHeight),
                child: SingleChildScrollView(child: state.active ? _Composer(state: state) : const _Ended()),
              ),
            ],
          );
          if (!wide) return chat;
          return Row(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Expanded(child: chat),
              const VerticalDivider(width: 1),
              SizedBox(
                width: box.maxWidth >= 1000 ? 340 : 280,
                child: _SessionInfo(state: state),
              ),
            ],
          );
        },
      ),
    );
  }
}

/// Context of the session (topic or interview questions) and the latest feedback (wide screens).
class _SessionInfo extends StatelessWidget {
  const _SessionInfo({required this.state});
  final ConversationState state;

  @override
  Widget build(BuildContext context) {
    final session = state.session!;
    final text = Theme.of(context).textTheme;
    final answered = session.turns.where((t) => t.isUser && t.status == TurnStatus.done).length;
    final last = session.turns.lastWhere(
      (t) => t.isUser && t.status == TurnStatus.done,
      orElse: () => const ConversationTurn(id: '', seq: 0, role: TurnRole.user, status: TurnStatus.queued, text: ''),
    );
    return ListView(
      key: const Key('conversation-info'),
      padding: const EdgeInsets.all(16),
      children: [
        Text(session.summary.kind.label, style: text.labelLarge),
        const SizedBox(height: 4),
        Text(session.context, style: text.bodyMedium),
        if (session.questions.isNotEmpty) ...[
          const SizedBox(height: 16),
          Text('Pertanyaan ($answered/${session.questions.length})', style: text.titleSmall),
          for (final (i, q) in session.questions.indexed)
            ListTile(
              dense: true,
              contentPadding: EdgeInsets.zero,
              leading: Icon(i < answered ? Icons.check_circle : Icons.radio_button_unchecked, size: 18),
              title: Text(q),
            ),
        ],
        if (last.id.isNotEmpty) ...[
          const SizedBox(height: 16),
          Text('Umpan balik terakhir', style: text.titleSmall),
          const SizedBox(height: 4),
          if (last.wpm != null) Text('Kecepatan: ${last.wpm!.round()} kata/menit'),
          if (last.feedback != null) Text(last.feedback!),
          GrammarFeedback(turn: last),
        ],
      ],
    );
  }
}

class _Ended extends StatelessWidget {
  const _Ended();

  @override
  Widget build(BuildContext context) => Material(
    color: Theme.of(context).colorScheme.surfaceContainer,
    child: const Padding(
      padding: EdgeInsets.all(16),
      child: Text('Sesi sudah diakhiri.', key: Key('conversation-ended'), textAlign: TextAlign.center),
    ),
  );
}

/// Text field, send and record buttons; stays above the keyboard and the home indicator.
class _Composer extends StatefulWidget {
  const _Composer({required this.state});
  final ConversationState state;

  @override
  State<_Composer> createState() => _ComposerState();
}

class _ComposerState extends State<_Composer> {
  final _controller = TextEditingController();

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  String _clock(Duration d) => '${d.inMinutes}:${(d.inSeconds % 60).toString().padLeft(2, '0')}';

  Future<void> _send() async {
    final text = _controller.text;
    if (text.trim().isEmpty) return;
    _controller.clear();
    await context.read<ConversationCubit>().sendText(text);
  }

  @override
  Widget build(BuildContext context) {
    final state = widget.state;
    final cubit = context.read<ConversationCubit>();
    final scheme = Theme.of(context).colorScheme;
    final recording = state.phase == ChatPhase.recording;
    final hint = state.waitingForReply
        ? 'Menunggu balasan…'
        : state.phase == ChatPhase.sending
        ? 'Mengirim…'
        : 'Tulis jawaban dalam bahasa Inggris';
    return Material(
      elevation: 3,
      color: scheme.surfaceContainer,
      child: Padding(
        padding: const EdgeInsets.fromLTRB(12, 8, 8, 8),
        child: MaxWidth(
          maxWidth: kMaxListWidth,
          child: recording
              ? Row(
                  spacing: 8,
                  children: [
                    Icon(Icons.fiber_manual_record, color: scheme.error),
                    Expanded(
                      child: Text(
                        'Merekam ${_clock(state.elapsed)} / ${_clock(cubit.maxDuration)}',
                        key: const Key('recording-clock'),
                      ),
                    ),
                    FilledButton.icon(
                      key: const Key('conversation-stop'),
                      style: FilledButton.styleFrom(backgroundColor: scheme.error, foregroundColor: scheme.onError),
                      onPressed: cubit.stopRecording,
                      icon: const Icon(Icons.send),
                      label: const Text('Kirim'),
                    ),
                  ],
                )
              : Row(
                  crossAxisAlignment: CrossAxisAlignment.end,
                  spacing: 4,
                  children: [
                    Expanded(
                      child: TextField(
                        key: const Key('conversation-input'),
                        controller: _controller,
                        enabled: state.canSend,
                        minLines: 1,
                        maxLines: 4,
                        maxLength: 1000,
                        textInputAction: TextInputAction.send,
                        onSubmitted: (_) => _send(),
                        decoration: InputDecoration(
                          hintText: hint,
                          hintMaxLines: 1,
                          counterText: '',
                          border: InputBorder.none,
                        ),
                      ),
                    ),
                    IconButton(
                      key: const Key('conversation-send'),
                      tooltip: 'Kirim',
                      onPressed: state.canSend ? _send : null,
                      icon: const Icon(Icons.send),
                    ),
                    IconButton.filled(
                      key: const Key('conversation-record'),
                      tooltip: 'Rekam jawaban',
                      onPressed: state.canSend ? cubit.startRecording : null,
                      icon: const Icon(Icons.mic),
                    ),
                  ],
                ),
        ),
      ),
    );
  }
}
