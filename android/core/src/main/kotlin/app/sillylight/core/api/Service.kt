@file:UseSerializers(UtcSerializer::class)

package app.sillylight.core.api

import kotlin.time.Instant
import kotlinx.serialization.Serializable
import kotlinx.serialization.UseSerializers

/** Error body, as `application/problem+json`. */
@Serializable
data class Problem(
    val type: String,
    val title: String,
    val status: Int,
    val code: ProblemCode,
    /** What to fix, when the caller can fix it. */
    val detail: String? = null,
)

@Serializable(with = ProblemCode.Wire::class)
enum class ProblemCode {
    InvalidRequest, Unauthorized, NotFound, NotCovered, MethodNotAllowed, RateLimited, LimitReached, PatchOutdated,
    OverBudget, TryAgain, UpstreamUnavailable, Internal, Unknown;

    internal object Wire : OpenEnum<ProblemCode>("ProblemCode", entries, Unknown)
}

@Serializable
data class Health(val status: HealthStatus, val inputs: List<InputAge>, val failures: List<FailureCount>)

@Serializable(with = HealthStatus.Wire::class)
enum class HealthStatus {
    Ok, Degraded, Down, Unknown;

    internal object Wire : OpenEnum<HealthStatus>("HealthStatus", entries, Unknown)
}

@Serializable
data class InputAge(val name: String, val updatedAt: Instant? = null, val maxAgeSecs: Long, val late: Boolean)

@Serializable
data class FailureCount(val name: String, val count: Int, val maxCount: Int, val tooMany: Boolean)
