package moe.mja.tobira.push

import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow

/** Bridge between the push service and in-app dialogs. */
object PushBus {
    val events = MutableSharedFlow<Map<String, String>>(extraBufferCapacity = 16)
    val status = MutableStateFlow("off")
}
