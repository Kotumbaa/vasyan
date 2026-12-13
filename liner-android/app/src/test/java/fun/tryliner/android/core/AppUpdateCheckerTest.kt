package `fun`.tryliner.android.core

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class AppUpdateCheckerTest {
    @Test
    fun compareSemVer_ordersVersionsCorrectly() {
        assertTrue(AppUpdateChecker.compareSemVer("0.4.0", "0.3.0") > 0)
        assertTrue(AppUpdateChecker.compareSemVer("v1.0.0", "0.9.9") > 0)
        assertEquals(0, AppUpdateChecker.compareSemVer("v0.4.0", "0.4.0"))
        assertTrue(AppUpdateChecker.compareSemVer("0.3.0", "0.4.0") < 0)
    }
}
