package com.leaktechnologies.eternal.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class OfflinePlayCountTest {
  @Test
  fun newerCountWinsAndAbsentSideKeepsTheOther() {
    assertEquals(27, mergedPlayCount(remote = null, local = 27))
    assertEquals(34, mergedPlayCount(remote = 34, local = null))
    assertEquals(34, mergedPlayCount(remote = 34, local = 27))
    assertEquals(34, mergedPlayCount(remote = 27, local = 34))
    assertEquals(34, mergedPlayCount(remote = 34, local = 34))
    assertNull(mergedPlayCount(remote = null, local = null))
  }
}
