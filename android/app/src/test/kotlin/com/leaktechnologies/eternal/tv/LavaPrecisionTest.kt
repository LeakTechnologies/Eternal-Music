package com.leaktechnologies.eternal.tv

import org.junit.Assert.assertEquals
import org.junit.Test

class LavaPrecisionTest {
  @Test
  fun productionAlwaysUsesTheExistingShader() {
    assertEquals("", lavaPrecisionPrefix(LavaPrecision.FullHighp, debug = false))
    assertEquals("", lavaPrecisionPrefix(LavaPrecision.MixedNoise, debug = false))
  }

  @Test
  fun onlyTheDebugMixedVariantEnablesTheExperiment() {
    assertEquals("", lavaPrecisionPrefix(LavaPrecision.FullHighp, debug = true))
    assertEquals(
      "#define LAVA_MIXED_PRECISION\n",
      lavaPrecisionPrefix(LavaPrecision.MixedNoise, debug = true),
    )
  }
}
