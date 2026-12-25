package app.sillylight.core.patch

import app.sillylight.core.api.PatchReply
import app.sillylight.core.api.PreviewReply
import app.sillylight.core.api.decodeOrNull
import app.sillylight.core.fixture

/** A real scan of the Royal Observatory in Greenwich, and the patch the server made from it. */
object Greenwich {
    val scan: Scan by lazy { (decodeOrNull(PreviewReply.serializer(), fixture("greenwich-preview")) as PreviewReply.Ready).preview.unpack()!! }
    val patch = (decodeOrNull(PatchReply.serializer(), fixture("greenwich-patch")) as PatchReply.Ready).patch
}
