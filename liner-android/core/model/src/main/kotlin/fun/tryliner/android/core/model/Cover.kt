package `fun`.tryliner.android.core.model

import kotlinx.serialization.Serializable

@Serializable
data class Cover(
    val url: String = "",
    val width: Int = 0,
    val height: Int = 0,
    val fallbackUrl: String? = null,
)
