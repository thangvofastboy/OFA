package io.github.thangvofastboy.ofa.remote

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.RemoteInput
import android.content.Context
import android.graphics.drawable.Icon
import android.os.Build

/**
 * Shared Android [NotificationManager] builder for OFA Remote alerts (blocked agents,
 * questions, proposals, and PC/agent finish events). Used both by background [BubbleService]
 * and foreground [HomeScreen] so alerts arrive reliably with or without Floating Bubble overlay.
 */
internal object Notifier {
    @Volatile private var channelsReady = false

    fun ensureChannels(context: Context) {
        if (channelsReady) return
        val manager = context.getSystemService(NotificationManager::class.java) ?: return
        manager.createNotificationChannel(
            NotificationChannel(NotificationContract.CHANNEL, context.getString(R.string.alerts), NotificationManager.IMPORTANCE_HIGH),
        )
        manager.createNotificationChannel(
            NotificationChannel(NotificationContract.CHANNEL_BLOCKED, context.getString(R.string.channel_blocked), NotificationManager.IMPORTANCE_HIGH),
        )
        manager.createNotificationChannel(
            NotificationChannel(NotificationContract.CHANNEL_PROPOSALS, context.getString(R.string.channel_proposals), NotificationManager.IMPORTANCE_DEFAULT),
        )
        manager.createNotificationChannel(
            NotificationChannel(NotificationContract.CHANNEL_EVENTS, context.getString(R.string.channel_events), NotificationManager.IMPORTANCE_HIGH),
        )
        channelsReady = true
    }

    fun build(context: Context, notice: Notice, locked: Boolean): Notification {
        val title = when {
            notice.title == null -> context.getString(R.string.alert_private)
            notice.kind == NoticeKind.BLOCKED -> context.getString(R.string.alert_blocked, notice.title)
            notice.kind == NoticeKind.PROPOSAL -> context.getString(R.string.notice_proposal, notice.title)
            notice.kind == NoticeKind.TASK -> context.getString(R.string.notice_task_approval, notice.title)
            notice.kind == NoticeKind.TASK_ENDED -> context.getString(R.string.notice_task_finished, notice.title)
            else -> notice.title
        }
        // A task notice's detail is the computer's wire reason or state; an unknown reason is left out.
        val detailText = when (notice.kind) {
            NoticeKind.TASK -> agentTaskReasonRes(notice.detail)?.let { context.getString(it) }
            NoticeKind.TASK_ENDED -> notice.detail?.let { context.getString(AgentTaskState.parse(it).labelRes(), it) }
            else -> notice.detail
        }
        val channelId = when (notice.kind) {
            NoticeKind.BLOCKED -> NotificationContract.CHANNEL_BLOCKED
            NoticeKind.PROPOSAL, NoticeKind.TASK -> NotificationContract.CHANNEL_PROPOSALS
            NoticeKind.EVENT, NoticeKind.TASK_ENDED -> NotificationContract.CHANNEL_EVENTS
        }
        val choiceActions = if (locked) emptyList() else notice.quickChoices.mapIndexed { index, choice ->
            choiceAction(context, notice, choice, index)
        }
        val actions = choiceActions + notice.actions.map { action(context, notice, it, locked) }
        val builder = alertBuilder(context, title, notice.group, channelId, notice.origin, notice.paneId, notice.id)
            .setSubText(notice.computer)
        detailText?.let { detail ->
            builder.setContentText(detail)
            if ('\n' in detail || detail.length > 48) {
                builder.setStyle(Notification.BigTextStyle().bigText(detail))
            }
        }
        actions.forEach(builder::addAction)
        // A watch may not honour setAuthenticationRequired, so it gets no buttons while locked.
        if (!locked && actions.isNotEmpty()) builder.extend(Notification.WearableExtender().addActions(actions))
        return builder.build()
    }

    fun post(context: Context, notice: Notice, locked: Boolean) {
        if (AppExit.exited(context)) return
        val manager = context.getSystemService(NotificationManager::class.java) ?: return
        ensureChannels(context)
        runCatching { manager.notify(notice.id, build(context, notice, locked)) }
    }

    /** Posts [notice] only if [NoticeLedger] has not recently posted an equivalent message. */
    fun postIfFresh(
        context: Context,
        notice: Notice,
        locked: Boolean,
        nowMs: Long = System.currentTimeMillis(),
    ): Boolean {
        // Before the ledger, so a notice skipped while exited is not counted as shown.
        if (AppExit.exited(context) || !NoticeLedger.tryRecordPost(context, notice, nowMs)) return false
        post(context, notice, locked)
        return true
    }

    fun alertBuilder(
        context: Context,
        title: String,
        group: String?,
        channelId: String = NotificationContract.CHANNEL,
        origin: String? = null,
        paneId: String? = null,
        requestId: Int = 0,
    ): Notification.Builder {
        val hidden = Notification.Builder(context, channelId)
            .setSmallIcon(R.drawable.ic_notify)
            .setContentTitle("OFA")
            .setContentText(context.getString(R.string.alert_private))
            .build()
        return Notification.Builder(context, channelId)
            .setSmallIcon(R.drawable.ic_notify)
            .setContentTitle(title)
            .setContentIntent(NotificationActions.openApp(context, requestId, origin, paneId))
            .setAutoCancel(true)
            .setOnlyAlertOnce(true)
            .setGroup(group)
            .setVisibility(Notification.VISIBILITY_PRIVATE)
            .setPublicVersion(hidden)
    }

    private fun choiceAction(
        context: Context,
        notice: Notice,
        choice: QuestionChoice,
        slotIndex: Int,
    ): Notification.Action {
        val label = choiceButtonLabel(choice)
        val icon = Icon.createWithResource(context, R.drawable.ic_notify)
        val builder = Notification.Action.Builder(
            icon,
            label,
            NotificationActions.choicePendingIntent(context, notice, choice, slotIndex),
        )
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) builder.setAuthenticationRequired(notice.authRequired)
        return builder.build()
    }

    private fun action(context: Context, notice: Notice, kind: NoticeAction, locked: Boolean): Notification.Action {
        val label = context.getString(
            when (kind) {
                NoticeAction.APPROVE -> R.string.approve
                NoticeAction.REJECT -> R.string.reject
                NoticeAction.REPLY -> if (notice.kind == NoticeKind.EVENT) R.string.notice_send_command else R.string.notice_reply
                NoticeAction.CHOOSE, NoticeAction.OPEN -> R.string.open
            },
        )
        val icon = Icon.createWithResource(context, R.drawable.ic_notify)
        val builder = Notification.Action.Builder(icon, label, NotificationActions.pendingIntent(context, notice, kind))
        if (kind == NoticeAction.REPLY) {
            val remote = RemoteInput.Builder(NotificationContract.REMOTE_INPUT_REPLY).setLabel(label)
            if (!locked && notice.question != null) {
                val extraChoices = remoteInputChoices(notice.question, notice.quickChoices)
                if (extraChoices.isNotEmpty()) {
                    remote.setChoices(extraChoices.toTypedArray())
                }
            }
            builder.addRemoteInput(remote.build())
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) builder.setAuthenticationRequired(notice.authRequired)
        return builder.build()
    }
}
