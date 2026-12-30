package com.leaktechnologies.eternal.data

import java.math.BigInteger
import java.security.MessageDigest

/**
 * Minimal Ed25519 verifier using java.math.BigInteger so release-manifest
 * verification works on every supported Android API level (minSdk 26) without
 * adding a cryptography dependency. Only public-key verification is implemented.
 */
internal object Ed25519 {
  private val Q = BigInteger.ONE.shiftLeft(255).subtract(BigInteger.valueOf(19))
  private val L = BigInteger.ONE.shiftLeft(252)
    .add(BigInteger("27742317777372353535851937790883648493"))
  private val D = BigInteger.valueOf(-121665)
    .multiply(inv(BigInteger.valueOf(121666)))
    .mod(Q)
  private val I = BigInteger.valueOf(2).modPow(Q.subtract(BigInteger.ONE).shiftRight(2), Q)
  private val BY = BigInteger.valueOf(4).multiply(inv(BigInteger.valueOf(5))).mod(Q)
  private val BASE = Point(xRecover(BY) ?: error("invalid curve base"), BY)

  private data class Point(val x: BigInteger, val y: BigInteger)

  fun verify(publicKey: ByteArray, message: ByteArray, signature: ByteArray): Boolean {
    if (publicKey.size != 32 || signature.size != 64) return false
    return try {
      val rBytes = signature.copyOfRange(0, 32)
      val s = littleEndian(signature.copyOfRange(32, 64))
      if (s >= L) return false
      val publicPoint = decodePoint(publicKey) ?: return false
      val rPoint = decodePoint(rBytes) ?: return false
      val digest = MessageDigest.getInstance("SHA-512")
        .digest(rBytes + publicKey + message)
      val h = littleEndian(digest).mod(L)
      val left = scalarMult(BASE, s)
      val right = add(rPoint, scalarMult(publicPoint, h))
      left == right
    } catch (_: Exception) {
      false
    }
  }

  private fun inv(value: BigInteger): BigInteger =
    value.mod(Q).modPow(Q.subtract(BigInteger.valueOf(2)), Q)

  private fun xRecover(y: BigInteger): BigInteger? {
    val y2 = y.multiply(y).mod(Q)
    val numerator = y2.subtract(BigInteger.ONE)
    val denominator = D.multiply(y2).add(BigInteger.ONE)
    if (denominator.mod(Q) == BigInteger.ZERO) return null
    val xx = numerator.multiply(inv(denominator)).mod(Q)
    var x = xx.modPow(Q.add(BigInteger.valueOf(3)).shiftRight(3), Q)
    if (x.multiply(x).subtract(xx).mod(Q) != BigInteger.ZERO) {
      x = x.multiply(I).mod(Q)
    }
    if (x.multiply(x).subtract(xx).mod(Q) != BigInteger.ZERO) return null
    if (x.testBit(0)) x = Q.subtract(x)
    return x
  }

  private fun decodePoint(encoded: ByteArray): Point? {
    if (encoded.size != 32) return null
    val sign = (encoded[31].toInt() and 0x80) != 0
    val yBytes = encoded.copyOf()
    yBytes[31] = (yBytes[31].toInt() and 0x7f).toByte()
    val y = littleEndian(yBytes)
    if (y >= Q) return null
    var x = xRecover(y) ?: return null
    if (x.testBit(0) != sign) x = Q.subtract(x)
    val point = Point(x, y)
    val left = y.multiply(y).subtract(x.multiply(x)).mod(Q)
    val right = BigInteger.ONE.add(D.multiply(x).multiply(x).multiply(y).multiply(y)).mod(Q)
    return if (left == right) point else null
  }

  private fun add(first: Point, second: Point): Point {
    val product = D.multiply(first.x).multiply(second.x).multiply(first.y).multiply(second.y)
    val plus = BigInteger.ONE.add(product).mod(Q)
    val minus = BigInteger.ONE.subtract(product).mod(Q)
    val x = first.x.multiply(second.y).add(second.x.multiply(first.y)).multiply(inv(plus)).mod(Q)
    val y = first.y.multiply(second.y).add(first.x.multiply(second.x)).multiply(inv(minus)).mod(Q)
    return Point(x, y)
  }

  private fun scalarMult(point: Point, scalar: BigInteger): Point {
    var result = Point(BigInteger.ZERO, BigInteger.ONE)
    var addend = point
    var remaining = scalar
    while (remaining > BigInteger.ZERO) {
      if (remaining.testBit(0)) result = add(result, addend)
      addend = add(addend, addend)
      remaining = remaining.shiftRight(1)
    }
    return result
  }

  private fun littleEndian(bytes: ByteArray): BigInteger =
    BigInteger(1, bytes.reversedArray())
}
